use std::process::{Command, Stdio};

use crate::assets::Asset;

/// Parse `scripts::ASSETS` as ES modules and check local static imports and re-exports
/// against the embedded URLs. Requires Node.js with VM modules on PATH only when called.
/// Does not execute scripts, fetch URLs, or check dynamic `import()` or bare names.
pub fn check_script_imports(scripts: &[Asset]) -> Result<(), String> {
    let sources = scripts
        .iter()
        .map(|asset| {
            std::str::from_utf8(asset.identity)
                .map(|source| (asset.path, source))
                .map_err(|error| format!("{}: {error}", asset.path))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut child = Command::new("node")
        .args(["--no-warnings", "--experimental-vm-modules", "-e", include_str!("imports.cjs")])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("check_script_imports requires Node.js on PATH: {error}"))?;
    let sent = serde_json::to_writer(child.stdin.take().unwrap(), &sources);
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!("script check failed ({}):\n{}", output.status, String::from_utf8_lossy(&output.stderr)));
    }
    sent.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(path: &'static str, source: &'static [u8]) -> Asset {
        crate::__private::asset(path, "text/javascript", source, b"", b"", "")
    }

    #[test]
    fn static_imports_are_resolved_against_shipped_urls_without_running_scripts() {
        if Command::new("node").arg("--version").output().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            eprintln!("skipping the optional script check because Node.js is absent");
            return;
        }
        let entry = script(
            "/scripts.hash/nested/main.js",
            br#"
                import "../init.js?version=1#part";
                export { x } from "/scripts.hash/init.js";
                import { x } from
                    '../init.js';
                import "https://example.org/third-party.js";
                import "//example.org/file.js";
                import "bare";
                // import "./comment.js";
                throw Error("not run");
                import("./lazy.js");
            "#,
        );
        check_script_imports(&[entry, script("/scripts.hash/init.js", b"export const x = 1;")]).unwrap();
        let missing = script("/other.js", br#"import "./absent.test.js"; export * from "./gone.js";"#);
        let error = check_script_imports(&[missing, script("/broken.js", b"export const")]).unwrap_err();
        for expected in ["/other.js: ./absent.test.js", "/other.js: ./gone.js", "/broken.js:"] {
            assert!(error.contains(expected), "{error}");
        }
    }
}
