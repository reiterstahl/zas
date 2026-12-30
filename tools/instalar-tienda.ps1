# Instala un paquete de tienda.ps1 para probarlo: lo firma con un certificado inventado, en el que confía este equipo.
# Solo para un equipo descartable. Uso: instalar-tienda.ps1 -Paquete Zas.msix
param([Parameter(Mandatory)][string]$Paquete)
$ErrorActionPreference = 'Stop'
$de = Get-Content "$PSScriptRoot\..\tienda\identidad.json" -Raw -Encoding utf8 | ConvertFrom-Json
$cert = New-SelfSignedCertificate -Type Custom -Subject $de.editor -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My `
  -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
$cer = "$Paquete.cer"; Export-Certificate -Cert $cert -FilePath $cer | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$signtool = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\10.*\x64\signtool.exe' | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
& $signtool.FullName sign /q /fd SHA256 /sha1 $cert.Thumbprint $Paquete; if ($LASTEXITCODE) { throw "signtool: $LASTEXITCODE" }
Add-AppxPackage $Paquete
Get-AppxPackage $de.nombre | Format-List Name, Version, PackageFamilyName, InstallLocation, Status
