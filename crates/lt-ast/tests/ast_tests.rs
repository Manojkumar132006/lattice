use lt_ast::AstEngine;
use lt_core::{Language, SymbolKind};

#[test]
fn extracts_rust_functions_methods_structs_traits_with_visibility() {
    let src = r#"
/// Public config struct.
pub struct Config {
    pub port: u16,
}

pub enum Mode {
    Fast,
    Safe,
}

pub trait Runner {
    fn run(&self);
}

impl Config {
    pub fn new(port: u16) -> Self {
        Self { port }
    }

    fn internal_check(&self) -> bool {
        self.port > 0
    }
}

pub fn top_level(x: i32) -> i32 {
    x + 1
}

fn helper() {}
"#;

    let engine = AstEngine::new();
    let symbols = engine
        .extract_symbols("src/lib.rs", src, Language::Rust)
        .unwrap();

    let by_name = |name: &str| {
        symbols
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("missing symbol {name}"))
    };

    assert_eq!(by_name("Config").kind, SymbolKind::Struct);
    assert!(by_name("Config").is_exported);

    assert_eq!(by_name("Mode").kind, SymbolKind::Enum);
    assert!(by_name("Mode").is_exported);

    assert_eq!(by_name("Runner").kind, SymbolKind::Trait);
    assert!(by_name("Runner").is_exported);

    assert_eq!(by_name("new").kind, SymbolKind::Method);
    assert!(by_name("new").is_exported);

    assert_eq!(by_name("internal_check").kind, SymbolKind::Method);
    assert!(!by_name("internal_check").is_exported);

    assert_eq!(by_name("top_level").kind, SymbolKind::Function);
    assert!(by_name("top_level").is_exported);

    assert_eq!(by_name("helper").kind, SymbolKind::Function);
    assert!(!by_name("helper").is_exported);
}

#[test]
fn logic_hash_ignores_comments_and_rustfmt_whitespace() {
    let a = r#"
pub fn compute(a: i32, b: i32) -> i32 {
    let sum = a + b;
    sum * 2
}
"#;

    let b = r#"
// Leading comment
pub   fn   compute(
    a: i32, // first arg
    b: i32, /* second arg */
) -> i32 {
    /* compute sum */
    let sum = a
        + b;
    sum * 2 // return doubled
}
"#;

    let engine = AstEngine::new();
    let syms_a = engine.extract_symbols("a.rs", a, Language::Rust).unwrap();
    let syms_b = engine.extract_symbols("a.rs", b, Language::Rust).unwrap();

    assert_eq!(syms_a[0].sig_hash, syms_b[0].sig_hash);
    assert_eq!(syms_a[0].body_hash, syms_b[0].body_hash);
    assert_eq!(syms_a[0].logic_hash, syms_b[0].logic_hash);
}

#[test]
fn dual_hash_distinguishes_signature_vs_body_mutations() {
    let base = "pub fn add(a: i32, b: i32) -> i32 { a + b }";
    let body_only_change = "pub fn add(a: i32, b: i32) -> i32 { a + b + 1 }";
    let sig_change = "pub fn add(a: i64, b: i64) -> i64 { a + b }";

    let engine = AstEngine::new();
    let s_base = &engine.extract_symbols("f.rs", base, Language::Rust).unwrap()[0];
    let s_body = &engine
        .extract_symbols("f.rs", body_only_change, Language::Rust)
        .unwrap()[0];
    let s_sig = &engine
        .extract_symbols("f.rs", sig_change, Language::Rust)
        .unwrap()[0];

    assert_eq!(s_base.sig_hash, s_body.sig_hash);
    assert_ne!(s_base.body_hash, s_body.body_hash);
    assert_ne!(s_base.logic_hash, s_body.logic_hash);

    assert_ne!(s_base.sig_hash, s_sig.sig_hash);
    assert_ne!(s_base.logic_hash, s_sig.logic_hash);
}

#[test]
fn skeleton_strips_bodies_and_preserves_doc_comments_and_structs() {
    let src = r#"
/// Important user record.
pub struct User {
    pub id: u64,
}

/// Greets a user with a long implementation body.
pub fn greet(user: &User) -> String {
    let prefix = "Hello";
    let suffix = "!";
    format!("{prefix}, user #{}{suffix}", user.id)
}

fn secret_helper() -> i32 {
    42
}
"#;

    let engine = AstEngine::new();
    let skel = engine
        .extract_skeleton_with_options("user.rs", src, Language::Rust, false)
        .unwrap();

    assert!(skel.skeleton_code.contains("/// Important user record."));
    assert!(skel.skeleton_code.contains("pub id: u64,"));
    assert!(skel.skeleton_code.contains("/// Greets a user with a long implementation body."));
    assert!(skel.skeleton_code.contains("pub fn greet(user: &User) -> String { /* ... */ }"));
    assert!(skel.skeleton_code.contains("fn secret_helper() -> i32 { /* ... */ }"));
    assert!(!skel.skeleton_code.contains("let prefix"));
    assert!(!skel.skeleton_code.contains("42"));

    let exported_only = engine
        .extract_skeleton_with_options("user.rs", src, Language::Rust, true)
        .unwrap();
    assert!(exported_only.skeleton_code.contains("pub fn greet"));
    assert!(!exported_only.skeleton_code.contains("secret_helper"));
}

#[test]
fn extracts_typescript_javascript_python_and_go_symbols_and_skeletons() {
    let engine = AstEngine::new();

    // TypeScript
    let ts_src = r#"
export interface AuthUser { id: string; }
export function verifyToken(tok: string): boolean {
    return tok.length > 0;
}
function internalHelper() { return 1; }
"#;
    let ts_skel = engine
        .extract_skeleton_with_options("auth.ts", ts_src, Language::TypeScript, false)
        .unwrap();
    assert!(ts_skel.symbols.iter().any(|s| s.name == "AuthUser" && s.kind == SymbolKind::Interface && s.is_exported));
    assert!(ts_skel.symbols.iter().any(|s| s.name == "verifyToken" && s.is_exported));
    assert!(ts_skel.symbols.iter().any(|s| s.name == "internalHelper" && !s.is_exported));
    assert!(ts_skel.skeleton_code.contains("{ /* ... */ }"));
    assert!(!ts_skel.skeleton_code.contains("tok.length"));

    // JavaScript
    let js_src = r#"
export class Store {
    get(key) { return key; }
}
export function openStore() { return new Store(); }
"#;
    let js_syms = engine
        .extract_symbols("store.js", js_src, Language::JavaScript)
        .unwrap();
    assert!(js_syms.iter().any(|s| s.name == "Store" && s.kind == SymbolKind::Class && s.is_exported));
    assert!(js_syms.iter().any(|s| s.name == "openStore" && s.is_exported));

    // Python
    let py_src = r#"
class Client:
    def fetch(self, url):
        # perform request
        return url

def _private_helper():
    return 42
"#;
    let py_skel = engine
        .extract_skeleton_with_options("client.py", py_src, Language::Python, false)
        .unwrap();
    assert!(py_skel.symbols.iter().any(|s| s.name == "Client" && s.kind == SymbolKind::Class && s.is_exported));
    assert!(py_skel.symbols.iter().any(|s| s.name == "fetch" && s.kind == SymbolKind::Method && s.is_exported));
    assert!(py_skel.symbols.iter().any(|s| s.name == "_private_helper" && !s.is_exported));
    assert!(py_skel.skeleton_code.contains("..."));
    assert!(!py_skel.skeleton_code.contains("return 42"));

    // Go
    let go_src = r#"
package main

type Server struct { Port int }

func StartServer(port int) error {
    return nil
}

func helper() {}
"#;
    let go_skel = engine
        .extract_skeleton_with_options("main.go", go_src, Language::Go, false)
        .unwrap();
    assert!(go_skel.symbols.iter().any(|s| s.name == "Server" && s.kind == SymbolKind::Struct && s.is_exported));
    assert!(go_skel.symbols.iter().any(|s| s.name == "StartServer" && s.is_exported));
    assert!(go_skel.symbols.iter().any(|s| s.name == "helper" && !s.is_exported));
    assert!(!go_skel.skeleton_code.contains("return nil"));
}

#[test]
fn extracts_java_c_cpp_csharp_and_ruby_symbols_and_skeletons() {
    let engine = AstEngine::new();

    // Java
    let java_src = r#"
public class AuthService {
    public boolean verify(String token) {
        return token != null;
    }
    private void audit() {}
}
"#;
    let java_skel = engine
        .extract_skeleton_with_options("AuthService.java", java_src, Language::Java, false)
        .unwrap();
    assert!(java_skel.symbols.iter().any(|s| s.name == "AuthService" && s.kind == SymbolKind::Class && s.is_exported));
    assert!(java_skel.symbols.iter().any(|s| s.name == "verify" && s.is_exported));
    assert!(java_skel.symbols.iter().any(|s| s.name == "audit" && !s.is_exported));
    assert!(!java_skel.skeleton_code.contains("token != null"));

    // C
    let c_src = r#"
struct Packet { int len; };
int send_packet(struct Packet *p) {
    return p->len;
}
static int local_only() { return 0; }
"#;
    let c_skel = engine
        .extract_skeleton_with_options("net.c", c_src, Language::C, false)
        .unwrap();
    assert!(c_skel.symbols.iter().any(|s| s.name == "Packet" && s.kind == SymbolKind::Struct));
    assert!(c_skel.symbols.iter().any(|s| s.name == "send_packet" && s.is_exported));
    assert!(c_skel.symbols.iter().any(|s| s.name == "local_only" && !s.is_exported));
    assert!(!c_skel.skeleton_code.contains("p->len"));

    // C++
    let cpp_src = r#"
class Engine { int speed; };
int run_engine() {
    return 100;
}
"#;
    let cpp_skel = engine
        .extract_skeleton_with_options("engine.cpp", cpp_src, Language::Cpp, false)
        .unwrap();
    assert!(cpp_skel.symbols.iter().any(|s| s.name == "Engine" && s.kind == SymbolKind::Class));
    assert!(cpp_skel.symbols.iter().any(|s| s.name == "run_engine"));
    assert!(!cpp_skel.skeleton_code.contains("100"));

    // C#
    let cs_src = r#"
public class OrderProcessor {
    public void Process() {
        var x = 1;
    }
}
"#;
    let cs_skel = engine
        .extract_skeleton_with_options("Order.cs", cs_src, Language::CSharp, false)
        .unwrap();
    assert!(cs_skel.symbols.iter().any(|s| s.name == "OrderProcessor" && s.kind == SymbolKind::Class && s.is_exported));
    assert!(cs_skel.symbols.iter().any(|s| s.name == "Process" && s.is_exported));
    assert!(!cs_skel.skeleton_code.contains("var x = 1"));

    // Ruby
    let rb_src = r#"
class Worker
  def perform(job)
    puts job
  end
end
"#;
    let rb_skel = engine
        .extract_skeleton_with_options("worker.rb", rb_src, Language::Ruby, false)
        .unwrap();
    assert!(rb_skel.symbols.iter().any(|s| s.name == "Worker" && s.kind == SymbolKind::Class));
    assert!(rb_skel.symbols.iter().any(|s| s.name == "perform"));
    assert!(!rb_skel.skeleton_code.contains("puts job"));
}
