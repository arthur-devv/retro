//! Keeps `ui/src/bindings.ts` in step with the types that cross to the
//! interface. After changing one, run `RIFT_BINDINGS=write cargo test`.

use rift_core::account::{
    AccountStage, CommunityRating, Keeping, Profile, ProjectOpinion, Provider, PublishedReview,
    ReviewDraft, ReviewPage, ReviewsOf, RiftAccount, SignInWays,
};
use rift_core::catalogue::*;
use rift_core::emulators::manager::*;
use rift_core::emulators::registry::Source;
use rift_core::engine::*;
use rift_core::files::{FileEntry, FileList};
use rift_core::hardware::{Graphics, Hardware, Helper, Need};
use rift_core::iidb::{ArtKind, Iidb, IidbResult};
use rift_core::launch::{Problem, ProblemKind};
use rift_core::library::{Compatibility, Console};
use rift_core::native::{NativeVersion, Runner, WindowsRunner};
use rift_core::performance::Performance;
use rift_core::pictures::{Folder, FolderEntry, Place};
use rift_core::portraits::Portraits;
use rift_core::ports::copy::{CopyCheck, Verdict};
use rift_core::ports::manager::{PortView, Ports};
use rift_core::projects::builds::System;
use rift_core::projects::describe::{Making, Maturity};
use rift_core::projects::manager::*;
use rift_core::projects::manifest::Role;
use rift_core::projects::matching::Evidence;
use rift_core::projects::opinion::{Outcome, Review};
use rift_core::query::{Facet, Facets, GameQuery, Sort};
use rift_core::release::NewRelease;
use rift_core::saves::Backup;
use rift_core::setup::{ConsoleChoice, FoundConsole, FoundGames, GamesPlace, Unsorted};
use rift_core::store::{LastSession, Status};
use ts_rs::{Config, TS};

macro_rules! declare {
    ($($t:ty),* $(,)?) => {{
        let config = Config::default();
        [$(format!("export {}\n", <$t>::decl(&config))),*].join("\n")
    }};
}

#[test]
fn the_interface_has_the_current_types() {
    let types = declare![
        Status,
        Game,
        Runner,
        NativeVersion,
        PlayOption,
        Performance,
        LastSession,
        Compatibility,
        GameDetails,
        Console,
        Facet,
        Facets,
        Running,
        Source,
        EmulatorStatus,
        SourceChoice,
        FirmwareView,
        FolderView,
        EmulatorView,
        Emulators,
        Action,
        Wish,
        Plan,
        PortView,
        Ports,
        Verdict,
        CopyCheck,
        Need,
        Backup,
        Importable,
        PortDetails,
        ConsoleSetup,
        GameSaves,
        Graphics,
        Helper,
        Hardware,
        Portraits,
        ArtKind,
        IidbResult,
        Iidb,
        System,
        Role,
        Evidence,
        Stage,
        ProjectJob,
        Account,
        Projects,
        Scope,
        Making,
        Maturity,
        Offer,
        ProjectSort,
        Standing,
        ProjectQuery,
        Outcome,
        Review,
        ProjectGame,
        ProjectRow,
        ProjectConsole,
        ScopeCounts,
        ProjectList,
        BuildView,
        InputView,
        OptionView,
        SliderView,
        BindingView,
        SettingView,
        ActionView,
        EditionView,
        ProjectDetails,
        ProjectChange,
        NewRelease,
        FileMatch,
        LostGame,
        LibraryKind,
        Provider,
        SignInWays,
        Keeping,
        Profile,
        AccountStage,
        RiftAccount,
        CommunityRating,
        PublishedReview,
        ReviewPage,
        ProjectOpinion,
        ReviewDraft,
        ReviewsOf,
        Snapshot,
        GamesPlace,
        FoundConsole,
        ConsoleChoice,
        Unsorted,
        FoundGames,
        ProblemKind,
        Problem,
        Report,
        Event,
        Sort,
        GameQuery,
        WindowsRunner,
        Place,
        FolderEntry,
        Folder,
        FileEntry,
        FileList,
        ControllerFamily,
        Release,
        Series,
        Collections,
        Decision,
        Have,
        ReleaseSort,
        ReleaseQuery,
        ReleaseChoice,
        Releases,
    ];
    let current =
        format!("// Generated from Rust by desktop/src/bindings.rs. Do not edit.\n\n{types}");
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/bindings.ts");
    if std::env::var("RIFT_BINDINGS").is_ok_and(|v| v == "write") {
        std::fs::write(path, &current).unwrap();
    }
    let saved = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        saved == current,
        "types changed: run RIFT_BINDINGS=write cargo test"
    );
}
