#!/usr/bin/env python3
"""Package the VS Code extension in vscode/ as a .vsix (refs #673).

Stdlib only — no vsce / npm download in the release workflow.
The extension version matches the herdr-rtui release line:
dev assets carry herdr-rtui-<base>.vsix beside the
<base>-pr<PR>-<stamp> binaries, formal assets carry
herdr-rtui-<tag-version>.vsix. --expect-version makes a
mismatch fail the release job before anything publishes,
instead of shipping a vsix that disagrees with its binaries.

Usage:
  python3 scripts/package-vsix.py --expect-version 0.2.14 [--out-dir dist]

Prints the vsix path and its sha256. Deterministic: fixed zip
timestamps and entry order, so the same tree packs byte-equal.
"""
import argparse
import hashlib
import json
import sys
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parent.parent
VSCODE = ROOT / "vscode"
# Fixed timestamp (zip epoch) for reproducible bytes.
ZIP_DATE = (1980, 1, 1, 0, 0, 0)

CONTENT_TYPES = (
    '<?xml version="1.0" encoding="utf-8"?>\n'
    '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
    '<Default Extension=".js" ContentType="application/javascript"/>'
    '<Default Extension=".json" ContentType="application/json"/>'
    '<Default Extension=".md" ContentType="text/markdown"/>'
    '<Default Extension=".svg" ContentType="image/svg+xml"/>'
    '<Default Extension=".txt" ContentType="text/plain"/>'
    '<Default Extension=".vsixmanifest" ContentType="text/xml"/>'
    "</Types>"
)


def manifest(pkg):
    repo = pkg.get("repository", {})
    repo_url = repo.get("url", "") if isinstance(repo, dict) else str(repo)
    engine = pkg.get("engines", {}).get("vscode", "")
    categories = ",".join(pkg.get("categories", ["Other"]))
    return f'''<?xml version="1.0" encoding="utf-8"?>
\t<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
\t\t<Metadata>
\t\t\t<Identity Language="en-US" Id="{escape(pkg["name"])}" Version="{escape(pkg["version"])}" Publisher="{escape(pkg["publisher"])}" />
\t\t\t<DisplayName>{escape(pkg.get("displayName", pkg["name"]))}</DisplayName>
\t\t\t<Description xml:space="preserve">{escape(pkg.get("description", ""))}</Description>
\t\t\t<Tags>terminal</Tags>
\t\t\t<Categories>{escape(categories)}</Categories>
\t\t\t<GalleryFlags>Public</GalleryFlags>
\t\t\t<Properties>
\t\t\t\t<Property Id="Microsoft.VisualStudio.Code.Engine" Value="{escape(engine)}" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Code.ExtensionDependencies" Value="" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Code.ExtensionPack" Value="" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="workspace" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Code.LocalizedLanguages" Value="" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Code.EnabledApiProposals" Value="" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Code.ExecutesCode" Value="true" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Services.Links.Source" Value="{escape(repo_url)}" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Services.Links.Getstarted" Value="{escape(repo_url)}" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Services.Links.GitHub" Value="{escape(repo_url)}" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Services.Links.Support" Value="{escape(repo_url.removesuffix('.git'))}/issues" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Services.Links.Learn" Value="{escape(repo_url.removesuffix('.git'))}#readme" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Services.GitHubFlavoredMarkdown" Value="true" />
\t\t\t\t<Property Id="Microsoft.VisualStudio.Services.Content.Pricing" Value="Free"/>
\t\t\t</Properties>
\t\t\t<License>extension/LICENSE.txt</License>
\t\t</Metadata>
\t\t<Installation>
\t\t\t<InstallationTarget Id="Microsoft.VisualStudio.Code"/>
\t\t</Installation>
\t\t<Dependencies/>
\t\t<Assets>
\t\t\t<Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" />
\t\t\t<Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/readme.md" Addressable="true" />
\t\t\t<Asset Type="Microsoft.VisualStudio.Services.Content.License" Path="extension/LICENSE.txt" Addressable="true" />
\t\t</Assets>
\t</PackageManifest>'''


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--expect-version", required=True,
                    help="rtui release-line version the vsix must match (X.Y.Z)")
    ap.add_argument("--out-dir", default="dist", help="output directory (default dist)")
    args = ap.parse_args()

    pkg = json.loads((VSCODE / "package.json").read_text(encoding="utf-8"))
    version = pkg["version"]
    if version != args.expect_version:
        print(f"package-vsix: vscode/package.json version {version} != "
              f"expected rtui release line {args.expect_version}; "
              f"bump the extension version to match before releasing",
              file=sys.stderr)
        return 1

    # (archive path, source path or generated text) — fixed order.
    entries = [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("extension.vsixmanifest", manifest(pkg)),
        ("extension/LICENSE.txt", VSCODE / "LICENSE"),
        ("extension/README.zh-TW.md", VSCODE / "README.zh-TW.md"),
        ("extension/extension.js", VSCODE / "extension.js"),
        # Shared renderer + panel.html host/SDK (refs #692
        # slice 5): extension.js requires renderer.js.
        ("extension/panel-host.js", VSCODE / "panel-host.js"),
        ("extension/panel-sdk.js", VSCODE / "panel-sdk.js"),
        ("extension/renderer.js", VSCODE / "renderer.js"),
        ("extension/media/icon.svg", VSCODE / "media" / "icon.svg"),
        ("extension/package.json", VSCODE / "package.json"),
        ("extension/readme.md", VSCODE / "README.md"),
    ]
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    out = out_dir / f"herdr-rtui-{version}.vsix"
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as zf:
        for arcname, source in entries:
            data = source.encode("utf-8") if isinstance(source, str) \
                else source.read_bytes()
            info = zipfile.ZipInfo(arcname, date_time=ZIP_DATE)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            zf.writestr(info, data)
    digest = hashlib.sha256(out.read_bytes()).hexdigest()
    print(out)
    print(f"sha256 {digest}  {out.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
