#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "==> Validating JSON files..."
for json_file in \
  package.json \
  language-configuration.json \
  syntaxes/demantoid.tmLanguage.json \
  snippets/demantoid.json; do
  python3 -m json.tool "$json_file" > /dev/null
  echo "  [OK] $json_file"
done

if command -v node >/dev/null 2>&1; then
  echo "==> Validating extension.js syntax with node --check..."
  node --check extension.js
  echo "  [OK] extension.js"
fi

echo "==> Building OpenXML VSIX package..."
python3 - <<'PY'
import json
import os
import zipfile
from xml.sax.saxutils import escape

with open("package.json", "r", encoding="utf-8") as f:
    pkg = json.load(f)

name = pkg["name"]
version = pkg["version"]
publisher = pkg["publisher"]
display_name = pkg.get("displayName", name)
description = pkg.get("description", "")
license_id = pkg.get("license", "MIT")
icon_rel = pkg.get("icon", "icons/demantoid.svg")
categories = ",".join(pkg.get("categories", ["Programming Languages"]))
tags = ",".join(pkg.get("keywords", []))
engine = pkg.get("engines", {}).get("vscode", "^1.80.0")

vsix_name = f"{name}-{version}.vsix"

content_types_xml = """<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".json" ContentType="application/json"/>
  <Default Extension=".js" ContentType="application/javascript"/>
  <Default Extension=".svg" ContentType="image/svg+xml"/>
  <Default Extension=".md" ContentType="text/markdown"/>
  <Default Extension=".txt" ContentType="text/plain"/>
  <Default Extension=".vsixmanifest" ContentType="text/xml"/>
</Types>
"""

manifest_xml = f"""<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="{escape(name)}" Version="{escape(version)}" Publisher="{escape(publisher)}"/>
    <DisplayName>{escape(display_name)}</DisplayName>
    <Description xml:space="preserve">{escape(description)}</Description>
    <Tags>{escape(tags)}</Tags>
    <Categories>{escape(categories)}</Categories>
    <GalleryFlags>Public</GalleryFlags>
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="{escape(engine)}"/>
      <Property Id="Microsoft.VisualStudio.Code.ExtensionDependencies" Value=""/>
      <Property Id="Microsoft.VisualStudio.Code.ExtensionPack" Value=""/>
      <Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="workspace"/>
      <Property Id="Microsoft.VisualStudio.Code.LocalizedLanguages" Value=""/>
      <Property Id="Microsoft.VisualStudio.Services.Links.Learn" Value="https://github.com/demantoid-lang/demantoid"/>
    </Properties>
    <License>{escape(license_id)}</License>
    <Icon>extension/{escape(icon_rel)}</Icon>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code"/>
  </Installation>
  <Dependencies/>
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Icons.Default" Path="extension/{escape(icon_rel)}" Addressable="true"/>
  </Assets>
</PackageManifest>
"""

files_to_pack = [
    "package.json",
    "extension.js",
    "language-configuration.json",
    "README.md",
    "icons/demantoid.svg",
    "syntaxes/demantoid.tmLanguage.json",
    "snippets/demantoid.json",
]

with zipfile.ZipFile(vsix_name, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    zf.writestr("[Content_Types].xml", content_types_xml)
    zf.writestr("extension.vsixmanifest", manifest_xml)
    for rel_path in files_to_pack:
        if not os.path.isfile(rel_path):
            raise FileNotFoundError(f"Missing required extension file: {rel_path}")
        zf.write(rel_path, f"extension/{rel_path}")

print(f"  [OK] Built {vsix_name} ({os.path.getsize(vsix_name)} bytes)")
PY

echo "==> Verifying VSIX archive integrity..."
python3 -m zipfile -t demantoid-lang-0.1.0.vsix
python3 -m zipfile -l demantoid-lang-0.1.0.vsix
echo "==> Done!"
