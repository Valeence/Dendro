# Installs the trial version next to this file, then opens it with the modules next to this file:
# those of GitHub are not the same, and are signed with another key.
# PowerShell reads ’ as ', so the texts are between double quotes.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Send-File($client) {
  $client.ReceiveTimeout = 5000
  $client.SendTimeout = 60000
  $stream = $client.GetStream()
  $reader = New-Object IO.StreamReader $stream
  $request = $reader.ReadLine()
  while ($reader.ReadLine()) { }
  $bytes = [byte[]]@()
  $status = '404 Not Found'
  if ($request -match '^GET /([a-z0-9.-]+) ' -and (Test-Path -LiteralPath (Join-Path $PSScriptRoot $Matches[1]) -PathType Leaf)) {
    $bytes = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot $Matches[1]))
    $status = '200 OK'
  }
  $head = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 $status`r`nContent-Length: $($bytes.Length)`r`nConnection: close`r`n`r`n")
  $stream.Write($head, 0, $head.Length)
  $stream.Write($bytes, 0, $bytes.Length)
}

try {
  if (Get-Process Dendro -ErrorAction SilentlyContinue) {
    Write-Host "Dendro est ouvert. Quitte-le : clic droit sur son icône, près de l’horloge."
    while (Get-Process Dendro -ErrorAction SilentlyContinue) { Start-Sleep -Milliseconds 500 }
    # Its modules close by themselves shortly after.
    Start-Sleep -Seconds 5
  }

  Write-Host "Installation de la version d’essai…"
  $setup = Start-Process (Join-Path $PSScriptRoot 'Dendro-Setup.exe') '/S' -PassThru -Wait
  if ($setup.ExitCode) { throw "L’installation a échoué ($($setup.ExitCode))." }

  $listener = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), 0
  $listener.Start()
  $env:DENDRO_FEED = "http://127.0.0.1:$($listener.LocalEndpoint.Port)/"
  $dendro = Start-Process (Join-Path $env:LOCALAPPDATA 'Dendro\Dendro.exe') -PassThru
  Write-Host "Les modules à essayer viennent de $env:DENDRO_FEED"
  Write-Host 'Laisse cette fenêtre ouverte pendant que tu les installes. Elle se ferme quand tu quittes Dendro.'

  while (-not $dendro.HasExited) {
    if (-not $listener.Pending()) { Start-Sleep -Milliseconds 50; continue }
    $client = $listener.AcceptTcpClient()
    try { Send-File $client } catch { Write-Host "Une demande a échoué : $_" } finally { $client.Close() }
  }
} catch {
  Write-Host "Ça n’a pas marché : $_"
  exit 1
}
