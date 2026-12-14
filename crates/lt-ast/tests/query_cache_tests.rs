use lt_ast::AstEngine;
use lt_core::Language;

fn sample_for_language(lang: Language) -> (&'static str, &'static str) {
    match lang {
        Language::Rust => (
            "lib.rs",
            "pub struct Foo { pub x: i32 }\npub fn bar(f: Foo) -> i32 { f.x + 1 }\n",
        ),
        Language::TypeScript => (
            "mod.ts",
            "export class Foo { x: number = 1; }\nexport function bar(n: number): number { return n + 1; }\n",
        ),
        Language::JavaScript => (
            "mod.js",
            "export class Foo { run() { return 1; } }\nexport function bar(n) { return n + 1; }\n",
        ),
        Language::Python => (
            "mod.py",
            "class Foo:\n    def run(self):\n        return 1\n\ndef bar(n):\n    return n + 1\n",
        ),
        Language::Go => (
            "mod.go",
            "package main\ntype Foo struct { X int }\nfunc Bar(n int) int { return n + 1 }\n",
        ),
        Language::Java => (
            "Foo.java",
            "public class Foo { public int bar(int n) { return n + 1; } }\n",
        ),
        Language::C => (
            "mod.c",
            "struct Foo { int x; };\nint bar(int n) { return n + 1; }\n",
        ),
        Language::Cpp => (
            "mod.cpp",
            "class Foo { public: int x; };\nint bar(int n) { return n + 1; }\n",
        ),
        Language::CSharp => (
            "Foo.cs",
            "public class Foo { public int Bar(int n) { return n + 1; } }\n",
        ),
        Language::Ruby => (
            "mod.rb",
            "class Foo\n  def bar(n)\n    n + 1\n  end\nend\n",
        ),
    }
}

const ALL_LANGUAGES: [Language; 10] = [
    Language::Rust,
    Language::TypeScript,
    Language::JavaScript,
    Language::Python,
    Language::Go,
    Language::Java,
    Language::C,
    Language::Cpp,
    Language::CSharp,
    Language::Ruby,
];

#[test]
fn repeated_calls_across_engines_and_threads_produce_identical_symbols_and_skeletons() {
    let baseline_engine = AstEngine::new();
    let baseline: Vec<_> = ALL_LANGUAGES
        .iter()
        .map(|&lang| {
            let (path, src) = sample_for_language(lang);
            let syms = baseline_engine.extract_symbols(path, src, lang).unwrap();
            let index_data = baseline_engine.extract_index_data(path, src, lang).unwrap();
            let skel = baseline_engine
                .extract_skeleton_with_options(path, src, lang, false)
                .unwrap();
            assert!(!syms.is_empty(), "expected symbols for {lang:?}");
            assert_eq!(syms.len(), index_data.len());
            (lang, syms, skel.skeleton_code)
        })
        .collect();

    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for _ in 0..4 {
            handles.push(s.spawn(|| {
                let engine = AstEngine::new();
                for (lang, expected_syms, expected_skel) in &baseline {
                    let (path, src) = sample_for_language(*lang);
                    let syms = engine.extract_symbols(path, src, *lang).unwrap();
                    let index_data = engine.extract_index_data(path, src, *lang).unwrap();
                    let skel = engine
                        .extract_skeleton_with_options(path, src, *lang, false)
                        .unwrap();
                    assert_eq!(syms.len(), expected_syms.len());
                    for (got, expected) in syms.iter().zip(expected_syms.iter()) {
                        assert_eq!(got.id, expected.id);
                        assert_eq!(got.name, expected.name);
                        assert_eq!(got.kind, expected.kind);
                        assert_eq!(got.sig_hash, expected.sig_hash);
                        assert_eq!(got.body_hash, expected.body_hash);
                        assert_eq!(got.logic_hash, expected.logic_hash);
                        assert_eq!(got.is_exported, expected.is_exported);
                    }
                    assert_eq!(index_data.len(), expected_syms.len());
                    assert_eq!(&skel.skeleton_code, expected_skel);
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
    });
}
