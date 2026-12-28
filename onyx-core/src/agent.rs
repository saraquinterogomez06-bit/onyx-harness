use crate::{
    llm::types::{Call, Tool},
    tools::fs_tools::*,
};
use anyhow::{bail, Context, Result};
use serde_json::json;
use std::path::Path;

pub fn reads() -> Vec<Tool> {
    vec![
        Tool {
            name: "repo_map".into(),
            description: "Signatures in a file or matching a symbol".into(),
            schema: json!({"type":"object","properties":{"filter":{"type":"string"}}}),
        },
        Tool {
            name: "list_files".into(),
            description: "List project files".into(),
            schema: json!({"type":"object","properties":{}}),
        },
        Tool {
            name: "grep_search".into(),
            description: "Find literal text in project files".into(),
            schema: json!({"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}),
        },
        Tool {
            name: "read_file_lines".into(),
            description: "Read lines, one-based inclusive, maximum 500".into(),
            schema: json!({"type":"object","properties":{"path":{"type":"string"},"start":{"type":"integer"},"end":{"type":"integer"}},"required":["path","start","end"]}),
        },
    ]
}

pub fn direct_tools() -> Vec<Tool> {
    let mut tools = reads();
    tools.push(patch());
    tools.push(Tool {
        name: "write_file".into(),
        description: "Create a UTF-8 file and its parents, or replace its entire content. Paths: project relative, absolute or ~/.".into(),
        schema: json!({"type":"object","properties":{"path":{"type":"string","minLength":1},"content":{"type":"string"}},"required":["path","content"],"additionalProperties":false}),
    });
    tools.push(Tool {
        name: "set_working_dir".into(),
        description: "Create or select the project folder, switch the active workspace and rebuild its repository map. Accepts relative, absolute and ~/ paths.".into(),
        schema: json!({"type":"object","properties":{"path":{"type":"string","minLength":1}},"required":["path"],"additionalProperties":false}),
    });
    tools.push(Tool {
        name: "run_command".into(),
        description: "Run a finite command in cwd (default: active project). Returns exit_code, stdout and stderr. Requires consent for changes or unknown operations.".into(),
        schema: json!({"type":"object","properties":{"cmd":{"type":"string","minLength":1},"cwd":{"type":"string"}},"required":["cmd"],"additionalProperties":false}),
    });
    tools.push(Tool {
        name: "verify_project".into(),
        description: "Run the project verifier on the current files. Patches are verified automatically.".into(),
        schema: json!({"type":"object","properties":{}}),
    });
    tools
}

pub fn patch() -> Tool {
    Tool {
        name: "apply_patch".into(),
        description: "Replace unique whole lines in an existing file with SEARCH/REPLACE blocks"
            .into(),
        schema: json!({"type":"object","properties":{"path":{"type":"string"},"patch":{"type":"string"}},"required":["path","patch"]}),
    }
}

pub fn read(root: &Path, map: &str, c: &Call) -> Result<String> {
    let arg = |k: &str| c.arguments[k].as_str().context("Falta argumento de texto");
    let line = |k: &str| {
        c.arguments[k]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .context("Línea inválida")
    };
    match c.name.as_str() {
        "repo_map" => {
            let filter = arg("filter").unwrap_or_default();
            if filter.is_empty() {
                return Ok(map.into());
            }
            let mut path = "";
            let mut results = Vec::new();
            for line in map.lines() {
                if !line.starts_with(' ') {
                    path = line
                }
                if path.contains(filter) || line.contains(filter) {
                    results.push(format!("{path} {line}"))
                }
            }
            Ok(results.join("\n"))
        }
        "list_files" => Ok(list_files(root)?
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")),
        "grep_search" => grep_search(root, arg("query")?),
        "read_file_lines" => {
            read_file_lines(root, Path::new(arg("path")?), line("start")?, line("end")?)
        }
        _ => bail!("El explorador solo puede leer"),
    }
}
