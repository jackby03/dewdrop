//! Article extraction: fetching, metadata, readable content and Markdown.
//!
//! ```no_run
//! use dewdrop_core::extract::{extract_from_html, RenderOptions};
//!
//! let page = "<html><head><title>Hola</title></head><body><p>Texto</p></body></html>";
//! let extraction = extract_from_html(page, "https://example.com/hola");
//! assert!(extraction.markdown.contains("Texto"));
//! # let _ = RenderOptions::default();
//! ```

pub mod fetch;
pub mod markdown;
pub mod meta;
pub mod readability;

pub use fetch::{FetchedPage, Fetcher, HttpFetcher};
pub use markdown::{RenderOptions, element_to_markdown, html_to_markdown};
pub use meta::PageMeta;
pub use readability::{Extraction, extract_from_html};
