//! Performance budget for the 1.0 target: 10 000 bookmarks.
//!
//! Ignored by default because it writes a 10k library; the QA gate runs it in
//! release mode. The library is cached under `target/tmp/perf-10k` so a
//! second local run measures instead of regenerating. CI starts cold.
//!
//! Budgets from `docs/plan-raindrop-local.md` (F7): startup under 1.5 s and
//! search under 100 ms with 10 000 bookmarks.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use pocket_core::index::SearchIndex;
use pocket_core::model::Article;
use pocket_core::{Library, search};

const ARTICLES: usize = 10_000;
const STARTUP_BUDGET: Duration = Duration::from_millis(1_500);
const SEARCH_BUDGET: Duration = Duration::from_millis(100);

fn cache_root() -> PathBuf {
    let base = option_env!("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/qa-tmp"));
    base.join("perf-10k")
}

fn body(index: usize) -> String {
    let paragraph = format!(
        "El marcador {index} habla de rendimiento, búsqueda y ficheros planos. \
         Una biblioteca grande debe abrirse rápido y responder sin bloquear la interfaz. \
         Este texto sintético rellena el índice con palabras repetidas y algunas únicas."
    );
    format!("# Artículo {index}\n\n{}\n", paragraph.repeat(4))
}

fn generate(library: &Library) {
    let existing = library.list().len();
    if existing == ARTICLES {
        return;
    }
    let started = Instant::now();
    for index in existing..ARTICLES {
        let url = format!("https://ejemplo{}.test/articulos/{}", index % 50, index);
        let mut article = Article::new(
            url,
            format!("Artículo sintético {index} sobre rendimiento y búsqueda"),
        );
        article.tags = vec![
            "rendimiento".to_string(),
            format!("grupo-{}", index % 20),
            format!("tema-{}", index % 7),
        ];
        article.notes = format!("nota del marcador {index}");
        article.description = format!("descripción breve del marcador {index}");
        article.favorite = index % 10 == 0;
        if index % 100 == 0 {
            article.status = pocket_core::Status::Read;
        }
        library
            .save_article(&mut article, &body(index), None)
            .expect("guardar artículo sintético");
    }
    println!(
        "generados {ARTICLES} marcadores en {:.1} s",
        started.elapsed().as_secs_f64()
    );
}

fn p95(samples: &mut [Duration]) -> Duration {
    samples.sort_unstable();
    samples[(samples.len() * 95).div_ceil(100) - 1]
}

#[test]
#[ignore = "banco de 10 000 marcadores; se ejecuta en la puerta de rendimiento"]
fn ten_thousand_bookmarks_meet_the_budgets() {
    let root = cache_root();
    std::fs::create_dir_all(&root).expect("carpeta del banco");
    let library = Library::open_or_create(root.join("library")).expect("biblioteca del banco");
    generate(&library);

    // Startup: walking articles/ and rebuilding the derived index is what the
    // app does before it can draw the first list. Split the phases so a
    // regression points at the right layer.
    let started = Instant::now();
    let scan = library.scan();
    let scan_time = started.elapsed();
    assert_eq!(scan.articles.len(), ARTICLES, "artículos escaneados");

    let started = Instant::now();
    let (stored, warnings) = library.read_all();
    let read_time = started.elapsed();
    assert!(warnings.is_empty(), "avisos: {warnings:?}");
    assert_eq!(stored.len(), ARTICLES, "artículos leídos");

    let started = Instant::now();
    let mut index = SearchIndex::new();
    let rebuilt = index.rebuild(&library).expect("reconstruir índice");
    let startup = started.elapsed();
    assert_eq!(rebuilt, ARTICLES, "artículos indexados");
    println!(
        "arranque: scan {:.1} ms, lectura {:.1} ms, scan + índice {:.1} ms",
        scan_time.as_secs_f64() * 1000.0,
        read_time.as_secs_f64() * 1000.0,
        startup.as_secs_f64() * 1000.0
    );

    let expressions = [
        "rendimiento",
        "#grupo-7",
        "type:link",
        "collection:ninguna",
        "domain:ejemplo13.test",
        "rendimiento \"ficheros planos\" -bloquear",
        "is:favorite",
        "created:>=2020-01-01",
        "tema-3",
        "palabra-que-no-existe",
    ];
    let mut slowest = Duration::ZERO;
    let mut all_samples = Vec::new();
    for expression in expressions {
        let parsed = search::parse(expression).expect("consulta válida");
        // Warm up, then measure a handful of runs.
        let _ = index.search(&parsed);
        let mut samples = Vec::new();
        for _ in 0..20 {
            let started = Instant::now();
            let _hits = index.search(&parsed);
            samples.push(started.elapsed());
        }
        let median = {
            let mut copy = samples.clone();
            copy.sort_unstable();
            copy[copy.len() / 2]
        };
        let worst = *samples.iter().max().expect("muestras");
        slowest = slowest.max(worst);
        println!(
            "{expression:<45} {median:>7.2} ms mediana, {worst:>7.2} ms peor",
            median = median.as_secs_f64() * 1000.0,
            worst = worst.as_secs_f64() * 1000.0
        );
        all_samples.extend(samples);
    }
    let p95 = p95(&mut all_samples);
    println!(
        "búsquedas: p95 {:.2} ms, peor {:.2} ms",
        p95.as_secs_f64() * 1000.0,
        slowest.as_secs_f64() * 1000.0
    );

    // A second startup over the same files is the realistic warm case.
    let started = Instant::now();
    let mut again = SearchIndex::new();
    again
        .rebuild(&library)
        .expect("reconstruir índice otra vez");
    println!(
        "segundo arranque: {:.1} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );

    assert!(
        p95 < SEARCH_BUDGET,
        "búsqueda p95 {p95:?} supera el presupuesto de {SEARCH_BUDGET:?}"
    );
    assert!(
        startup < STARTUP_BUDGET,
        "arranque {startup:?} supera el presupuesto de {STARTUP_BUDGET:?}"
    );
}
