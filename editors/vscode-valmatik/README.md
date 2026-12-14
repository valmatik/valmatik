# ValMatik XML (VS Code Extension)

Can Matik, `Apache-2.0 OR MIT`

Build the CLI with `cargo build --release --bin valmatik`. In a trusted workspace, launch the editor with `code --extensionDevelopmentPath="$PWD/editors/vscode-valmatik" .`. Set `valmatik.executable` to the absolute path of the release binary (or add it to `PATH`), set `valmatik.schematron` to `["examples/xray/total.sch"]`, and reload the window.

Open `examples/xray/invoice.xml` to inspect inline UTF-16 diagnostics, related line contributors, and hover explanations (`BT-106 = Σ BT-131`). Configure your production XSD and Schematron layers separately. With empty lists, only XML well-formedness is checked. Files stay local and are sent only to the child `valmatik lsp` process on your machine.
