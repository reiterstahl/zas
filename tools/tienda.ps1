# Arma el paquete MSIX que se sube a la Microsoft Store. Va sin firmar: lo firma Microsoft al aprobarlo.
# Uso: tienda.ps1 -Programa carpeta -Salida Zas.msix
# La carpeta trae zas.exe y LICENCIAS.txt. La versión sale de Cargo.toml, y el nombre y el editor,
# de tienda\identidad.json: son los que da Partner Center al reservar el nombre.
param([Parameter(Mandatory)][string]$Programa, [Parameter(Mandatory)][string]$Salida)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$de = Get-Content "$raiz\tienda\identidad.json" -Raw -Encoding utf8 | ConvertFrom-Json
$version = (Select-String "$raiz\Cargo.toml" -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
$sdk = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\10.*\x64\makeappx.exe' |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1).DirectoryName
$c = Join-Path ([IO.Path]::GetTempPath()) "tienda-$([guid]::NewGuid())"
New-Item $c -ItemType Directory | Out-Null
try {
  foreach ($a in 'zas.exe', 'LICENCIAS.txt') { Copy-Item "$Programa\$a" "$c\$a" }
  Copy-Item "$raiz\tienda\logos" $c -Recurse
  $m = Get-Content "$raiz\tienda\AppxManifest.xml" -Raw -Encoding utf8
  foreach ($v in @{ NOMBRE = $de.nombre; EDITOR = $de.editor; AUTOR = $de.autor; TITULO = $de.titulo; MENU = $de.menu; VERSION = $version }.GetEnumerator()) {
    $m = $m.Replace("@$($v.Key)@", [Security.SecurityElement]::Escape($v.Value)) }
  [IO.File]::WriteAllText("$c\AppxManifest.xml", $m)
  # El índice de los textos y de los logos de cada tamaño. Los textos van adentro; las carpetas de idioma, no.
  Copy-Item "$raiz\tienda\textos" "$c\Strings" -Recurse
  $config = "$c.xml"
  & "$sdk\makepri.exe" createconfig /cf $config /dq en-US /o | Out-Null; if ($LASTEXITCODE) { throw "makepri createconfig: $LASTEXITCODE" }
  # Sin esto, separa los idiomas en otros paquetes.
  $x = [xml](Get-Content $config -Raw); $p = $x.SelectSingleNode('//packaging'); if ($p) { [void]$p.ParentNode.RemoveChild($p) }; $x.Save($config)
  & "$sdk\makepri.exe" new /pr $c /cf $config /mn "$c\AppxManifest.xml" /of "$c\resources.pri" /o | Out-Null; if ($LASTEXITCODE) { throw "makepri new: $LASTEXITCODE" }
  Remove-Item "$c\Strings" -Recurse
  & "$sdk\makeappx.exe" pack /o /d $c /p $Salida | Out-Null; if ($LASTEXITCODE) { throw "makeappx: $LASTEXITCODE" }
} finally { Remove-Item $c, "$c.xml" -Recurse -Force -ErrorAction Ignore }
$sdk
