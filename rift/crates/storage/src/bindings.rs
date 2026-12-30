//! What crosses to an interface written in TypeScript. `bindings.ts` is
//! generated from this list: run `RIFT_BINDINGS=write cargo test --features ts`
//! after changing one of the types.

use ts_rs::{Config, TS};

use crate::error::{Error, Kind};
use crate::{Category, StorageRef, classify::FileKind, clean, import, integrity, manager, migrate, saves, storage, usage};

pub fn typescript() -> String {
    // JSON numbers are exact up to 9 petabytes.
    let config = Config::default().with_large_int("number");
    macro_rules! declare {
        ($($t:ty),* $(,)?) => { [$(format!("export {}\n", <$t>::decl(&config))),*].join("\n") };
    }
    let types = declare![
        Category,
        StorageRef,
        FileKind,
        Kind,
        Error,
        storage::State,
        storage::Folder,
        manager::Overview,
        usage::Place,
        usage::Row,
        usage::Usage,
        import::Status,
        import::Item,
        import::Found,
        import::Imported,
        integrity::Verified,
        integrity::Duplicates,
        clean::Junk,
        clean::Cleaned,
        saves::Backup,
        saves::Restored,
        migrate::Phase,
        migrate::Progress,
        migrate::Record,
        migrate::Line,
        migrate::UnitPreview,
        migrate::Preview,
    ];
    format!("// Generated from Rust by src/bindings.rs. Do not edit.\n\n{types}")
}

#[test]
fn the_interface_has_the_current_types() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/bindings.ts");
    let current = typescript();
    if std::env::var("RIFT_BINDINGS").is_ok_and(|v| v == "write") {
        std::fs::write(path, &current).unwrap();
    }
    assert!(
        std::fs::read_to_string(path).unwrap_or_default() == current,
        "types changed: run RIFT_BINDINGS=write cargo test --features ts"
    );
}
