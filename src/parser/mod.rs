pub mod rust_ast;
pub mod workspace;

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    Function,
    Struct,
    Enum,
    Trait,
    Impl,
    Const,
    Static,
    TypeAlias,
    Macro,
}

impl SymbolKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Function => "FN",
            Self::Struct => "STRUCT",
            Self::Enum => "ENUM",
            Self::Trait => "TRAIT",
            Self::Impl => "IMPL",
            Self::Const => "CONST",
            Self::Static => "VAR",
            Self::TypeAlias => "TYPE",
            Self::Macro => "MACRO",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ParsedSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub line: usize,
    pub is_pub: bool,
    pub signature: String,
    pub is_unsafe: bool,
    pub calls: Vec<String>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TraitImplInfo {
    pub trait_name: String,
    pub target_type: String,
    pub file_path: PathBuf,
    pub rel_path: String,
    pub line: usize,
    pub methods: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub path: PathBuf,
    pub rel_path: String,
    pub crate_name: String,
    pub module_path: String,
    pub is_entry: bool,
    pub loc: usize,
    pub complexity: usize,
    pub unsafe_count: usize,
    pub mod_decls: Vec<String>,
    pub use_paths: Vec<String>,
    pub symbols: Vec<ParsedSymbol>,
    pub trait_impls: Vec<TraitImplInfo>,
    pub parse_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepKind {
    Normal,
    Dev,
    Build,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CrateDep {
    pub name: String,
    pub req: String,
    pub kind: DepKind,
    pub features: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CrateInfo {
    pub name: String,
    pub version: String,
    pub manifest_path: PathBuf,
    pub root_dir: PathBuf,
    pub is_workspace_member: bool,
    pub license: Option<String>,
    pub dependencies: Vec<CrateDep>,
}

#[derive(Debug, Clone)]
pub struct ParsedWorkspace {
    pub root: PathBuf,
    pub name: String,
    pub crates: Vec<CrateInfo>,
    pub files: Vec<ParsedFile>,
}
