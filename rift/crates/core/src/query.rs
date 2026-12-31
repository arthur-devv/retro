//! Which games a view shows, and in what order.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::library::{Game, Library};
use crate::store::{Progress, Status};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Status,
    Franchise,
    Title,
    ReleaseYear,
    LastPlayed,
    PlayTime,
    Added,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct GameQuery {
    /// Empty for every console, as are the other lists for every value.
    pub console: String,
    pub search: String,
    /// Only favourites, or only the others.
    pub favourites: Option<bool>,
    pub played: bool,
    pub status: Option<Status>,
    pub genres: Vec<String>,
    pub decades: Vec<String>,
    pub franchises: Vec<String>,
    pub sort: Sort,
    pub descending: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Facet {
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
pub struct Facets {
    pub genres: Vec<Facet>,
    pub decades: Vec<Facet>,
    pub franchises: Vec<Facet>,
}

fn genres(field: &str) -> impl Iterator<Item = &str> {
    field
        .split([';', ',', '/'])
        .map(str::trim)
        .filter(|g| !g.is_empty())
}

fn decade(year: i32) -> Option<String> {
    (year >= 1970).then(|| format!("{}s", year / 10 * 10))
}

fn contains(text: &str, lower: &str) -> bool {
    text.to_lowercase().contains(lower)
}

impl GameQuery {
    fn accepts(&self, game: &Game, progress: &Progress, search: &str) -> bool {
        let any = |wanted: &[String], has: &dyn Fn(&str) -> bool| {
            wanted.is_empty() || wanted.iter().any(|w| has(w))
        };
        (self.console.is_empty() || game.console == self.console)
            && self.favourites.is_none_or(|f| progress.favorite == f)
            && (!self.played || progress.play_count > 0)
            && self.status.is_none_or(|s| progress.status() == s)
            && (search.is_empty()
                || contains(&game.title, search)
                || contains(&game.version(), search))
            && any(&self.genres, &|w| genres(&game.genre).any(|g| g == w))
            && any(&self.decades, &|w| {
                decade(game.release_year).as_deref() == Some(w)
            })
            && any(&self.franchises, &|w| game.franchise == w)
    }

    /// The IDs of matching games.
    pub fn run(&self, library: &Library, progress: impl Fn(&str) -> Progress) -> Vec<String> {
        let search = self.search.trim().to_lowercase();
        let mut rows: Vec<_> = library
            .games
            .iter()
            .map(|g| (g, progress(&g.id)))
            .filter(|(g, p)| self.accepts(g, p, &search))
            .map(|(g, p)| (SortTitle::new(&g.sort_by), g.title.to_lowercase(), g, p))
            .collect();
        rows.sort_by(|(at, a_title, a, ap), (bt, b_title, b, bp)| {
            let order = match self.sort {
                Sort::Status => (ap.status() as u8).cmp(&(bp.status() as u8)),
                Sort::Franchise => Ordering::Equal,
                Sort::Title => a_title.cmp(b_title),
                Sort::ReleaseYear => a.release_year.cmp(&b.release_year),
                Sort::LastPlayed => ap.last_played.cmp(&bp.last_played),
                Sort::PlayTime => ap.play_time.cmp(&bp.play_time),
                Sort::Added => a.added.cmp(&b.added),
            }
            // Then by series, in release order.
            .then_with(|| at.cmp(bt));
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
        rows.into_iter().map(|(_, _, g, _)| g.id.clone()).collect()
    }
}

/// The library writes "series|line|year|title". Comparing field by field
/// keeps the separator out of it: "castlevania" and "castlevania ii" would
/// otherwise compare '|' against ' '.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct SortTitle(Vec<Field>);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Number(i64),
    Text(String),
}

impl SortTitle {
    fn new(text: &str) -> Self {
        let field = |(i, part): (usize, &str)| match part.parse() {
            Ok(number) if i == 1 || i == 2 => Field::Number(number),
            _ => Field::Text(part.to_lowercase()),
        };
        Self(text.split('|').enumerate().map(field).collect())
    }
}

pub fn facets(library: &Library) -> Facets {
    let tally = |minimum: u32, names: &dyn Fn(&Game) -> Vec<String>| {
        let mut counts = BTreeMap::<String, u32>::new();
        for game in &library.games {
            let mut own = names(game);
            own.sort();
            own.dedup();
            own.into_iter()
                .for_each(|name| *counts.entry(name).or_default() += 1);
        }
        counts
            .into_iter()
            .filter(|(_, n)| *n >= minimum)
            .map(|(name, count)| Facet { name, count })
            .collect()
    };
    Facets {
        genres: tally(1, &|g| genres(&g.genre).map(str::to_owned).collect()),
        decades: tally(1, &|g| decade(g.release_year).into_iter().collect()),
        // A series of one game is just a game.
        franchises: tally(2, &|g| {
            Some(g.franchise.clone())
                .filter(|f| !f.is_empty())
                .into_iter()
                .collect()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, sort: &str, year: i32, genre: &str) -> Game {
        Game {
            id: id.into(),
            title: id.into(),
            sort_by: sort.into(),
            release_year: year,
            genre: genre.into(),
            ..Default::default()
        }
    }

    fn library() -> Library {
        let mut library = Library::default();
        library.games = vec![
            game(
                "Simon's Quest",
                "castlevania ii: simon's quest",
                1987,
                "Platform, Action",
            ),
            game(
                "Mega Man 10",
                "mega man|2|2010|mega man 10",
                2010,
                "Platform",
            ),
            game(
                "Mega Man X",
                "mega man|10|1993|mega man x",
                1993,
                "Shooter; Platform",
            ),
            game("Castlevania", "castlevania", 1986, "Action/Platform"),
        ];
        library
    }

    fn progress(id: &str) -> Progress {
        Progress {
            favorite: id == "Castlevania",
            play_count: u32::from(id == "Mega Man X"),
            chosen: (id == "Castlevania").then_some(Status::Completed),
            ..Default::default()
        }
    }

    #[test]
    fn sorts_by_status_then_series() {
        let query = GameQuery::default();
        assert_eq!(
            query.run(&library(), progress),
            ["Mega Man X", "Simon's Quest", "Mega Man 10", "Castlevania"]
        );
        let query = GameQuery {
            sort: Sort::Franchise,
            ..Default::default()
        };
        assert_eq!(
            query.run(&library(), progress),
            ["Castlevania", "Simon's Quest", "Mega Man 10", "Mega Man X"]
        );
        let query = GameQuery {
            sort: Sort::ReleaseYear,
            descending: true,
            ..Default::default()
        };
        assert_eq!(query.run(&library(), progress)[0], "Mega Man 10");
    }

    #[test]
    fn filters_combine() {
        let run = |q: GameQuery| q.run(&library(), progress);
        assert_eq!(
            run(GameQuery {
                favourites: Some(true),
                ..Default::default()
            }),
            ["Castlevania"]
        );
        assert_eq!(
            run(GameQuery {
                search: " MEGA ".into(),
                decades: vec!["1990s".into()],
                ..Default::default()
            }),
            ["Mega Man X"]
        );
        assert_eq!(
            run(GameQuery {
                genres: vec!["Shooter".into(), "Action".into()],
                ..Default::default()
            })
            .len(),
            3
        );
        assert_eq!(
            run(GameQuery {
                status: Some(Status::Unplayed),
                ..Default::default()
            })
            .len(),
            2
        );
    }

    #[test]
    fn counts_facets() {
        let facets = facets(&library());
        assert_eq!(
            facets.genres[1],
            Facet {
                name: "Platform".into(),
                count: 4
            }
        );
        assert_eq!(facets.decades.len(), 3);
    }
}
