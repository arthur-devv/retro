//! Says why repositories count or not: `why < node ids`, with a token.

use std::io::Read;
use std::sync::Arc;

use rift_core::network::Https;
use rift_core::projects::builds;
use rift_core::projects::classify::classify;
use rift_core::projects::github::GitHub;

#[tokio::main]
async fn main() {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    let nodes: Vec<String> = text.split_whitespace().map(Into::into).collect();
    let token = std::env::var("GITHUB_TOKEN").unwrap_or_default();
    let github = GitHub::new(Arc::new(Https::default()), token);
    for some in nodes.chunks(50) {
        for r in github.details(some).await.unwrap() {
            let files: Vec<_> = r
                .releases
                .iter()
                .flat_map(|r| &r.files)
                .map(|f| &*f.name)
                .take(6)
                .collect();
            let build = builds::current(&r.releases).is_some();
            println!(
                "{:?} build={build} {} | {} | {files:?}",
                classify(&r, false),
                r.name,
                r.about
            );
        }
    }
}
