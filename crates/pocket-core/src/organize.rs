//! Deterministic organisation rules.
//!
//! This is the "no AI required" path: a small, explainable rule set that turns the
//! current folders (which often come from browser folders or tags) into a stable
//! hierarchy, and finds exact duplicates. Nothing is deleted unless the caller
//! asks for it.
//!
//! The rules are intentionally conservative: when a bookmark already lives in a
//! folder we understand, that folder wins. Domains and keywords are used for the
//! bookmarks that are unfiled or in a folder we do not recognise.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::Result;
use crate::library::Library;
use crate::model::Article;
use crate::text;

/// A proposed folder move.
#[derive(Debug, Clone)]
pub struct Move {
    pub id: String,
    pub title: String,
    pub url: String,
    pub from: Option<String>,
    pub to: String,
}

/// Bookmarks pointing to the same page after normalisation.
#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub key: String,
    pub keep: String,
    pub remove: Vec<String>,
}

/// What applying the plan would do.
#[derive(Debug, Clone, Default)]
pub struct OrganizeSummary {
    pub total: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub duplicates: usize,
    pub by_folder: BTreeMap<String, usize>,
}

/// A reviewable organisation plan.
#[derive(Debug, Clone, Default)]
pub struct OrganizePlan {
    pub moves: Vec<Move>,
    pub duplicates: Vec<DuplicateGroup>,
    pub summary: OrganizeSummary,
}

impl OrganizePlan {
    /// Whether applying it would change anything.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.duplicates.is_empty()
    }
}

/// Result of applying a plan.
#[derive(Debug, Clone, Default)]
pub struct OrganizeApplied {
    pub moved: usize,
    pub deleted: usize,
}

/// Folders we know how to merge, matched case-insensitively on the current path.
const FOLDER_RULES: &[(&str, &str)] = &[
    ("hacking", "Seguridad/Hacking"),
    ("hacks", "Seguridad/Hacking"),
    ("ethical hacking", "Seguridad/Hacking"),
    ("ctf", "Seguridad/CTF"),
    ("tools-ctf", "Seguridad/CTF"),
    ("soc", "Seguridad/SOC"),
    ("programacion", "Desarrollo/Programación"),
    ("programación", "Desarrollo/Programación"),
    ("dev", "Desarrollo/Programación"),
    ("opensource", "Desarrollo/Open Source"),
    ("open source", "Desarrollo/Open Source"),
    ("competitive", "Desarrollo/Competitivo"),
    ("ia", "IA"),
    ("art", "Diseño/Arte"),
    ("diseño", "Diseño"),
    ("videos", "Entretenimiento/Vídeos"),
    ("vídeos", "Entretenimiento/Vídeos"),
    ("games", "Entretenimiento/Juegos"),
    ("juegos", "Entretenimiento/Juegos"),
    ("lectura", "Lectura"),
    ("references", "Lectura/Referencia"),
    ("referencias", "Lectura/Referencia"),
    ("mail", "Productividad/Correo"),
    ("correo", "Productividad/Correo"),
    ("finanzas", "Finanzas"),
    ("compras", "Compras"),
    ("socials", "Social"),
    ("social", "Social"),
    ("qatu", "Proyectos/Qatu"),
];

/// Folders that say nothing useful: bookmarks there are reclassified by domain.
const GENERIC_FOLDERS: &[&str] = &["common", "hidden", "otros", "unsorted", "sin clasificar"];

/// Security hosts that deserve their own subfolder.
const SECURITY_DOMAIN_RULES: &[(&str, &str)] = &[
    ("hackthebox.com", "Seguridad/Plataformas"),
    ("hackthebox.eu", "Seguridad/Plataformas"),
    ("academy.hackthebox.com", "Seguridad/Plataformas"),
    ("tryhackme.com", "Seguridad/Plataformas"),
    ("cyberwarfare.live", "Seguridad/Plataformas"),
    ("hackliberty.org", "Seguridad/Plataformas"),
    ("hackmyvm.eu", "Seguridad/Plataformas"),
    ("cyberskyline.com", "Seguridad/Plataformas"),
    ("vulnyx.com", "Seguridad/Plataformas"),
    ("smashthestack.org", "Seguridad/Plataformas"),
    ("blackshades.net", "Seguridad/Plataformas"),
    ("comptia.org", "Seguridad/Certificaciones"),
    ("eccouncil.org", "Seguridad/Certificaciones"),
    ("isc2.org", "Seguridad/Certificaciones"),
    ("offsec.com", "Seguridad/Certificaciones"),
    ("sans.org", "Seguridad/Certificaciones"),
    ("portswigger.net", "Seguridad/Herramientas"),
    ("hacktricks.xyz", "Seguridad/Herramientas"),
    ("ired.team", "Seguridad/Herramientas"),
    ("gtfobins.github.io", "Seguridad/Herramientas"),
    ("shodan.io", "Seguridad/Herramientas"),
    ("webhook.site", "Seguridad/Herramientas"),
    ("digger.tools", "Seguridad/Herramientas"),
    ("macosforpentesters.cl", "Seguridad/Herramientas"),
];

/// Hosts that clearly belong to one folder.
const DOMAIN_RULES: &[(&str, &str)] = &[
    ("github.com", "Desarrollo/Repositorios"),
    ("gitlab.com", "Desarrollo/Repositorios"),
    ("codeberg.org", "Desarrollo/Repositorios"),
    ("radicle.xyz", "Desarrollo/Repositorios"),
    ("docs.google.com", "Productividad/Documentos"),
    ("drive.google.com", "Productividad/Documentos"),
    ("mail.google.com", "Productividad/Correo"),
    ("hackthebox.com", "Seguridad/Hacking"),
    ("hackthebox.eu", "Seguridad/Hacking"),
    ("tryhackme.com", "Seguridad/Hacking"),
    ("portswigger.net", "Seguridad/Hacking"),
    ("hacktricks.xyz", "Seguridad/Hacking"),
    ("ired.team", "Seguridad/Hacking"),
    ("gtfobins.github.io", "Seguridad/Hacking"),
    ("comptia.org", "Seguridad/Hacking"),
    ("eccouncil.org", "Seguridad/Hacking"),
    ("cyberwarfare.live", "Seguridad/Hacking"),
    ("hackliberty.org", "Seguridad/Hacking"),
    ("macosforpentesters.cl", "Seguridad/Hacking"),
    ("codechef.com", "Desarrollo/Competitivo"),
    ("hackerrank.com", "Desarrollo/Competitivo"),
    ("leetcode.com", "Desarrollo/Competitivo"),
    ("codeforces.com", "Desarrollo/Competitivo"),
    ("upc.edu.pe", "Universidad"),
    ("aulavirtual.upc.edu.pe", "Universidad"),
    ("moodle.org", "Universidad"),
    ("youtube.com", "Entretenimiento/Vídeos"),
    ("youtu.be", "Entretenimiento/Vídeos"),
    ("netflix.com", "Entretenimiento/Vídeos"),
    ("twitch.tv", "Entretenimiento/Vídeos"),
    ("amazon.com", "Compras"),
    ("aliexpress.com", "Compras"),
    ("mercadolibre.com", "Compras"),
    ("ebay.com", "Compras"),
    ("figma.com", "Diseño"),
    ("dribbble.com", "Diseño"),
    ("behance.net", "Diseño"),
    ("fonts.google.com", "Diseño"),
    ("openai.com", "IA"),
    ("huggingface.co", "IA"),
    ("anthropic.com", "IA"),
    ("wikipedia.org", "Lectura/Referencia"),
    ("medium.com", "Lectura"),
    ("substack.com", "Lectura"),
    ("f95zone.to", "Entretenimiento"),
    ("vndb.org", "Entretenimiento"),
    ("nhentai.net", "Entretenimiento"),
    ("allthefallen.moe", "Entretenimiento"),
    ("cunnyverse.moe", "Entretenimiento"),
    ("openload.mov", "Entretenimiento"),
    ("kikuri.moe", "Entretenimiento"),
    ("cunnyverse.moe", "Entretenimiento"),
    ("mu.lv", "Entretenimiento"),
    ("chess.com", "Entretenimiento/Juegos"),
    ("chessclub.com", "Entretenimiento/Juegos"),
    ("lichess.org", "Entretenimiento/Juegos"),
    ("discord.com", "Social"),
    ("x.com", "Social"),
    ("twitter.com", "Social"),
    ("unir.net", "Universidad"),
    ("sharepoint.com", "Universidad"),
    ("kontrol0.com", "Otros"),
];

/// Keywords in the title, tried in order when there is no folder or domain match.
const KEYWORD_RULES: &[(&str, &str)] = &[
    ("ctf", "Seguridad/CTF"),
    ("capture the flag", "Seguridad/CTF"),
    ("hack", "Seguridad/Hacking"),
    ("pentest", "Seguridad/Hacking"),
    ("exploit", "Seguridad/Hacking"),
    ("vulnerab", "Seguridad/Hacking"),
    ("rust", "Desarrollo/Programación"),
    ("python", "Desarrollo/Programación"),
    ("javascript", "Desarrollo/Programación"),
    ("typescript", "Desarrollo/Programación"),
    ("react", "Desarrollo/Programación"),
    ("docker", "Desarrollo/Programación"),
    ("kubernetes", "Desarrollo/Programación"),
    ("programaci", "Desarrollo/Programación"),
    ("curso", "Aprendizaje"),
    ("tutorial", "Aprendizaje"),
    ("guía", "Aprendizaje"),
    ("aprender", "Aprendizaje"),
    ("diseño", "Diseño"),
    ("tipograf", "Diseño"),
    ("color", "Diseño"),
    ("juego", "Entretenimiento/Juegos"),
    ("game", "Entretenimiento/Juegos"),
    ("steam", "Entretenimiento/Juegos"),
    ("video", "Entretenimiento/Vídeos"),
    ("película", "Entretenimiento/Vídeos"),
    ("serie", "Entretenimiento/Vídeos"),
    ("banco", "Finanzas"),
    ("cripto", "Finanzas"),
    ("inversi", "Finanzas"),
    ("universidad", "Universidad"),
    ("unsa", "Universidad"),
    ("libro", "Lectura"),
    ("manga", "Lectura"),
];

/// The folder a bookmark should live in.
#[must_use]
pub fn target_folder(article: &Article) -> String {
    if let Some(folder) = &article.folder {
        if GENERIC_FOLDERS
            .iter()
            .any(|generic| folder.trim().eq_ignore_ascii_case(generic))
        {
            // Keep looking: the domain or the title says more than "common".
        } else {
            if let Some(target) = remap_folder(folder) {
                return refine_security(target, &article.domain()).to_string();
            }
            // A folder we do not know: keep it, trimmed and normalised.
            if let Some(normalised) = text::normalize_folder(folder) {
                return normalised;
            }
        }
    }

    let host = article.domain().to_ascii_lowercase();
    if let Some(target) = domain_match(&host) {
        return refine_security(target, &host).to_string();
    }

    let haystack = format!(
        "{} {}",
        article.title.to_lowercase(),
        article.tags.join(" ").to_lowercase()
    );
    for (keyword, folder) in KEYWORD_RULES {
        if haystack.contains(keyword) {
            return refine_security(folder, &host).to_string();
        }
    }

    "Otros".to_string()
}

fn refine_security<'a>(folder: &'a str, host: &str) -> &'a str {
    if folder != "Seguridad/Hacking" && folder != "Seguridad/CTF" {
        return folder;
    }
    for (domain, target) in SECURITY_DOMAIN_RULES {
        if host == *domain || host.ends_with(&format!(".{domain}")) {
            return target;
        }
    }
    folder
}

fn remap_folder(folder: &str) -> Option<&'static str> {
    let trimmed = folder.trim().trim_matches('/');
    for (from, to) in FOLDER_RULES {
        if trimmed.eq_ignore_ascii_case(from) {
            return Some(to);
        }
        // `Seguridad/Hacking` already matches its target.
        if trimmed.eq_ignore_ascii_case(to) {
            return Some(to);
        }
    }
    None
}

fn domain_match(host: &str) -> Option<&'static str> {
    for (domain, folder) in DOMAIN_RULES {
        if host == *domain || host.ends_with(&format!(".{domain}")) {
            return Some(folder);
        }
    }
    None
}

/// Normalise a URL for duplicate detection.
///
/// Drops the scheme, `www.`, the fragment, tracking parameters and a trailing
/// slash, and sorts the remaining query parameters.
#[must_use]
pub fn duplicate_key(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let mut host = parsed.host_str()?.to_ascii_lowercase();
    if let Some(stripped) = host.strip_prefix("www.") {
        host = stripped.to_string();
    }
    let mut path = parsed.path().trim_end_matches('/').to_string();
    if path.is_empty() {
        path.push('/');
    }
    let mut query: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(key, _)| !is_tracking(key))
        .map(|(key, value)| (key.to_lowercase(), value.to_string()))
        .collect();
    query.sort();
    let query = query
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    Some(if query.is_empty() {
        format!("{host}{path}")
    } else {
        format!("{host}{path}?{query}")
    })
}

fn is_tracking(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.starts_with("utm_")
        || matches!(
            key.as_str(),
            "fbclid"
                | "gclid"
                | "ref"
                | "ref_src"
                | "source"
                | "mc_cid"
                | "mc_eid"
                | "igshid"
                | "pli"
        )
}

/// Build the plan without touching the library.
#[must_use]
pub fn plan(library: &Library) -> OrganizePlan {
    let articles = library.list();
    let tree = crate::collections::CollectionTree::load(library).unwrap_or_default();
    let mut moves = Vec::new();
    let mut by_folder: BTreeMap<String, usize> = BTreeMap::new();
    let mut changed = 0;
    let mut unchanged = 0;

    for article in &articles {
        // The collection is the source of truth in v2; the folder field is only
        // the v1 mirror and may be missing on imported bookmarks.
        let current_folder = article
            .collection_id
            .as_deref()
            .and_then(|id| tree.path(id).ok())
            .or_else(|| article.folder.clone());
        let mut effective = article.clone();
        effective.folder = current_folder.clone();
        let target = target_folder(&effective);
        *by_folder.entry(target.clone()).or_insert(0) += 1;
        if current_folder.as_deref() != Some(target.as_str()) {
            changed += 1;
            moves.push(Move {
                id: article.id.clone(),
                title: article.display_title().to_string(),
                url: article.url.clone(),
                from: current_folder,
                to: target,
            });
        } else {
            unchanged += 1;
        }
    }

    // Duplicates: group by normalised URL and keep the best candidate.
    let mut groups: BTreeMap<String, Vec<&Article>> = BTreeMap::new();
    for article in &articles {
        if let Some(key) = duplicate_key(&article.url) {
            groups.entry(key).or_default().push(article);
        }
    }
    let mut duplicates = Vec::new();
    for (key, mut group) in groups {
        if group.len() < 2 {
            continue;
        }
        group.sort_by_key(|article| {
            // Prefer the copy with text, then the one with more tags, then the oldest.
            (
                std::cmp::Reverse(article.word_count.unwrap_or(0)),
                std::cmp::Reverse(article.tags.len()),
                article.saved_at.clone(),
            )
        });
        let keep = group[0].id.clone();
        let remove = group
            .iter()
            .skip(1)
            .map(|article| article.id.clone())
            .collect::<Vec<_>>();
        duplicates.push(DuplicateGroup { key, keep, remove });
    }

    OrganizePlan {
        summary: OrganizeSummary {
            total: articles.len(),
            changed,
            unchanged,
            duplicates: duplicates.iter().map(|group| group.remove.len()).sum(),
            by_folder,
        },
        moves,
        duplicates,
    }
}

/// Apply a plan: move folders and (optionally) delete exact duplicates.
pub fn apply(
    library: &Library,
    plan: &OrganizePlan,
    delete_duplicates: bool,
) -> Result<OrganizeApplied> {
    let mut applied = OrganizeApplied::default();
    let mut tree = crate::collections::CollectionTree::load(library).unwrap_or_default();
    for change in &plan.moves {
        let mut article = match library.load_meta(&change.id) {
            Ok(article) => article,
            Err(_) => continue,
        };
        // v2 stores organisation only as collectionId; `folder` is legacy and
        // must not be rewritten as a mirror.
        if let Ok(collection) = tree.ensure_path(&change.to) {
            article.set_collection(Some(collection.id));
        }
        if library.save_metadata(&mut article).is_err() {
            // A bookmark that disappeared between plan and apply is skipped.
            continue;
        }
        applied.moved += 1;
    }
    if applied.moved > 0 {
        tree.save(library)?;
    }
    if delete_duplicates {
        for group in &plan.duplicates {
            for id in &group.remove {
                if library.delete(id).is_ok() {
                    applied.deleted += 1;
                }
            }
        }
    }
    Ok(applied)
}

/// Every folder in the plan with its count, for previews.
#[must_use]
pub fn folder_counts(plan: &OrganizePlan) -> Vec<(String, usize)> {
    plan.summary
        .by_folder
        .iter()
        .map(|(folder, count)| (folder.clone(), *count))
        .collect()
}

/// Distinct top-level folders, for a compact summary.
#[must_use]
pub fn top_level(plan: &OrganizePlan) -> BTreeSet<String> {
    plan.summary
        .by_folder
        .keys()
        .map(|folder| folder.split('/').next().unwrap_or(folder).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn article(url: &str, title: &str, folder: Option<&str>, tags: &[&str]) -> Article {
        let mut article = Article::new(url, title);
        article.folder = folder.map(str::to_string);
        article.tags = tags.iter().map(|tag| (*tag).to_string()).collect();
        article
    }

    #[test]
    fn known_folders_are_merged() {
        assert_eq!(
            target_folder(&article("https://x.test", "x", Some("hacking"), &[])),
            "Seguridad/Hacking"
        );
        assert_eq!(
            target_folder(&article("https://x.test", "x", Some("hacks"), &[])),
            "Seguridad/Hacking"
        );
        assert_eq!(
            target_folder(&article("https://x.test", "x", Some("tools-ctf"), &[])),
            "Seguridad/CTF"
        );
        assert_eq!(
            target_folder(&article("https://x.test", "x", Some("programacion"), &[])),
            "Desarrollo/Programación"
        );
        assert_eq!(
            target_folder(&article("https://x.test", "x", Some("qatu"), &[])),
            "Proyectos/Qatu"
        );
    }

    #[test]
    fn unknown_folders_are_kept() {
        assert_eq!(
            target_folder(&article("https://x.test", "x", Some("Mi carpeta"), &[])),
            "Mi carpeta"
        );
    }

    #[test]
    fn domains_decide_for_unfiled_bookmarks() {
        assert_eq!(
            target_folder(&article(
                "https://docs.google.com/document/d/1",
                "Doc",
                None,
                &[]
            )),
            "Productividad/Documentos"
        );
        assert_eq!(
            target_folder(&article(
                "https://github.com/rust-lang/rust",
                "Rust",
                None,
                &[]
            )),
            "Desarrollo/Repositorios"
        );
        assert_eq!(
            target_folder(&article(
                "https://academy.hackthebox.com/x",
                "Curso",
                None,
                &[]
            )),
            "Seguridad/Plataformas"
        );
        assert_eq!(
            target_folder(&article("https://portswigger.net/x", "Curso", None, &[])),
            "Seguridad/Herramientas"
        );
        assert_eq!(
            target_folder(&article(
                "https://aulavirtual.upc.edu.pe/x",
                "Curso",
                None,
                &[]
            )),
            "Universidad"
        );
    }

    #[test]
    fn keywords_are_the_last_resort() {
        assert_eq!(
            target_folder(&article(
                "https://blog.test/post",
                "Introducción al pentest",
                None,
                &[]
            )),
            "Seguridad/Hacking"
        );
        assert_eq!(
            target_folder(&article("https://tienda.test/x", "Comprar", None, &[])),
            "Otros"
        );
    }

    #[test]
    fn duplicate_keys_ignore_tracking_and_case() {
        let a = duplicate_key("https://www.Example.com/Path/?utm_source=x&b=2&a=1").unwrap();
        let b = duplicate_key("http://example.com/Path?a=1&b=2").unwrap();
        assert_eq!(a, b);
        assert_ne!(duplicate_key("https://example.com/Path?a=1").unwrap(), a);
    }

    #[test]
    fn plan_and_apply_move_folders_and_delete_exact_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        let mut a = Article::new("https://example.com/p?utm_source=x", "Hack the box writeup");
        let mut b = Article::new("https://example.com/p", "Hack the box writeup");
        let mut c = Article::new("https://github.com/foo/bar", "Repo");
        for article in [&mut a, &mut b, &mut c] {
            library.save_article(article, "", None).unwrap();
        }

        let plan = plan(&library);
        assert_eq!(plan.summary.total, 3);
        assert_eq!(plan.duplicates.len(), 1);
        assert_eq!(plan.duplicates[0].remove.len(), 1);
        let moved = apply(&library, &plan, true).unwrap();
        assert_eq!(moved.moved, 3);
        assert_eq!(moved.deleted, 1);
        assert_eq!(library.list().len(), 2);

        let keeper = library.load_meta(&plan.duplicates[0].keep).unwrap();
        let tree = crate::collections::CollectionTree::load(&library).unwrap();
        assert_eq!(
            tree.path(keeper.collection_id.as_deref().unwrap()).unwrap(),
            "Seguridad/Hacking"
        );
        assert!(keeper.folder.is_none());
        let repo = library.load_meta(&c.id).unwrap();
        assert_eq!(
            tree.path(repo.collection_id.as_deref().unwrap()).unwrap(),
            "Desarrollo/Repositorios"
        );
        assert!(repo.folder.is_none());
    }

    #[test]
    fn treatment_of_unsorted_bookmarks() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        let mut article = Article::new("https://raro.test/x", "algo");
        library.save_article(&mut article, "", None).unwrap();
        let plan = plan(&library);
        assert_eq!(plan.moves.len(), 1);
        assert_eq!(plan.moves[0].to, "Otros");
        assert_eq!(top_level(&plan).len(), 1);
        assert_eq!(folder_counts(&plan), vec![("Otros".to_string(), 1)]);
    }
}
