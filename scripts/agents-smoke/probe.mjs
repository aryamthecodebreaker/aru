import fs from "node:fs";
const v = {
  A: { command: '"C:\\lab\\a b\\node.exe" C:\\lab\\rec.js A' },
  B: { command: 'C:\\lab\\a^ b\\node.exe C:\\lab\\rec.js B' },
  C: { command: 'C:\\lab\\ab\\node.exe C:\\lab\\rec.js C' },
  D: { command: "exit 0", commandWindows: '"C:\\lab\\a b\\node.exe" C:\\lab\\rec.js D' },
  E: { command: '& "C:\\lab\\a b\\node.exe" C:\\lab\\rec.js E' },
  F: { command: '""C:\\lab\\a b\\node.exe" C:\\lab\\rec.js F"' },
  G: { command: '"C:\\lab\\ab\\node.exe" C:\\lab\\rec.js G' },
};
fs.writeFileSync("C:/lab/cx/hooks.json", JSON.stringify({ hooks: { UserPromptSubmit: Object.values(v).map((h) => ({ hooks: [{ type: "command", timeout: 20, ...h }] })) } }, null, 1));
fs.writeFileSync("C:/lab/cx/config.toml", 'model = "gpt-6-sol"\nmodel_provider = "mock"\n[model_providers.mock]\nname = "mock"\nbase_url = "http://127.0.0.1:8098/v1"\nwire_api = "responses"\nenv_key = "FAKE_KEY"\n[projects.\'C:\\lab\\proj\']\ntrust_level = "trusted"\n');
