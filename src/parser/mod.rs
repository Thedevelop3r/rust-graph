pub mod polyglot;
pub mod rust_ast;
pub mod workspace;

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[allow(dead_code)]
pub enum SourceLanguage {
    #[default]
    Rust,
    C,
    Cpp,
    JavaScript,
    TypeScript,
    Python,
    Go,
    Java,
    CSharp,
    Other,
}

impl SourceLanguage {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "rs" => Some(Self::Rust),
            "c" | "h" => Some(Self::C),
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Some(Self::Cpp),
            "js" | "jsx" | "mjs" | "cjs" => Some(Self::JavaScript),
            "ts" | "tsx" | "mts" | "cts" => Some(Self::TypeScript),
            "py" | "pyi" => Some(Self::Python),
            "go" => Some(Self::Go),
            "java" => Some(Self::Java),
            "cs" => Some(Self::CSharp),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::Java => "Java",
            Self::CSharp => "C#",
            Self::Other => "Other",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Rust => "RS",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::JavaScript => "JS",
            Self::TypeScript => "TS",
            Self::Python => "PY",
            Self::Go => "GO",
            Self::Java => "JAVA",
            Self::CSharp => "C#",
            Self::Other => "SRC",
        }
    }

    pub fn is_c_or_cpp(self) -> bool {
        matches!(self, Self::C | Self::Cpp)
    }
}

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
    pub language: SourceLanguage,
    pub is_entry: bool,
    pub loc: usize,
    pub complexity: usize,
    pub unsafe_count: usize,
    pub mod_decls: Vec<String>,
    pub use_paths: Vec<String>,
    pub ffi_refs: Vec<String>,
    pub symbols: Vec<ParsedSymbol>,
    pub trait_impls: Vec<TraitImplInfo>,
    pub parse_error: Option<String>,
    /// If this file is a filesystem symlink, stores its normalized target path.
    pub symlink_target: Option<String>,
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
    pub has_rust_cargo: bool,
    pub crates: Vec<CrateInfo>,
    pub files: Vec<ParsedFile>,
}
