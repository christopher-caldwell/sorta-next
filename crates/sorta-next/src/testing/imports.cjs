// Parse the embedded sources only. Never link or evaluate a site's modules.
const { readFileSync } = require("node:fs");
const { SourceTextModule } = require("node:vm");
const scripts = new Map(JSON.parse(readFileSync(0, "utf8")));

for (const [path, source] of scripts) {
    try {
        const module = new SourceTextModule(source, { identifier: path });
        const imports = module.moduleRequests?.map(request => request.specifier) ?? module.dependencySpecifiers;
        for (const specifier of imports) {
            if (!/^(?:\.\.?\/|\/(?!\/))/.test(specifier)) continue;
            const target = new URL(specifier, new URL(path, "https://site.invalid"));
            if (!scripts.has(target.pathname)) {
                console.error(`${path}: ${specifier} resolves to missing script ${target.pathname}`);
                process.exitCode = 1;
            }
        }
    } catch (error) {
        console.error(`${path}: ${error.message}`);
        process.exitCode = 1;
    }
}
