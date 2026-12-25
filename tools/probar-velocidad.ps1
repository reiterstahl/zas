# Mide si la versión de dist/ abre más lento que las que bajó referencias.sh. Pensado para GitHub Actions.
param([string]$Modo = 'gdi', [int]$Corridas = 41)
$ErrorActionPreference = 'Stop'
$m = Join-Path (Split-Path $PSScriptRoot) 'medir'
New-Item -ItemType Directory -Force "$m\nueva", "$m\control" | Out-Null
Copy-Item "$m\..\dist\zas.exe" "$m\nueva"; Copy-Item "$m\..\dist\medidor.exe" $m
Copy-Item "$m\anterior\zas.exe" "$m\control"
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
$visores = foreach ($v in 'nueva', 'anterior', 'control', 'estable') { '--visor'; "$v=$m\$v\zas.exe|--pintor $Modo" }
& "$m\medidor.exe" --solo Ninguno @visores --completo --corridas $Corridas | Out-File "$m\salida.txt" -Encoding utf8
if ($LASTEXITCODE -ne 0) { Get-Content "$m\salida.txt" -Tail 20; throw 'El medidor no terminó' }
Get-Content "$m\resultados\resumen.md" -TotalCount 7 -Encoding utf8
python "$PSScriptRoot\velocidad.py" "$m\resultados\medidas.csv" --titulo "Velocidad: $Modo" --nueva nueva --contra anterior estable --control anterior control --salida "$m\resultados\veredicto.md"
$sale = $LASTEXITCODE
$veredicto = [IO.File]::ReadAllText("$m\resultados\veredicto.md")
Write-Host $veredicto
if ($env:GITHUB_STEP_SUMMARY) { [IO.File]::AppendAllText($env:GITHUB_STEP_SUMMARY, $veredicto + "`n") }
exit $sale
