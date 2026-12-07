//! Open Pocket core library.
//!
//! The library on disk is the source of truth: one directory per article with a
//! portable `article.json` plus a readable `content.md`. Everything else (search
//! index, sync state, caches) is derived and can be rebuilt from those files.
//! The crate is deliberately UI-agnostic: the desktop app, the local API server
//! and the CLI all build on top of these modules.

pub mod ai;
pub mod assets;
pub mod browser_bookmarks;
pub mod collections;
pub mod config;
pub mod error;
pub mod extract;
pub mod fsutil;
pub mod highlights;
pub mod ids;
pub mod import_export;
pub mod index;
mod index_cache;
pub mod library;
pub mod migrate;
pub mod model;
pub mod organize;
pub mod raindrop;
pub mod search;
pub mod service;
pub mod sync;
pub mod text;
pub mod time;

pub use collections::{Collection, CollectionTree, CollectionView, TRASH_ID, UNSORTED_ID};
pub use error::{Error, Result};
pub use highlights::{Highlight, HighlightColor, HighlightEntry};
pub use library::{Library, StoredArticle};
pub use model::{Article, ArticleKind, Status};
pub use service::{ArticlePatch, SaveOutcome, SaveRequest, Service};

/// Version of the on-disk library format understood by this build.
pub const LIBRARY_SCHEMA_VERSION: u32 = 2;

/// Version of the metadata document written in every `article.json`.
///
/// New v2 fields are additive, so the document version stays at 1: a v1 reader
/// ignores them and a v2 reader accepts an old file.
pub const ARTICLE_SCHEMA_VERSION: u32 = 1;

/// Version string reported by the API, the CLI and the GUI.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
