<#
.SYNOPSIS
Consulta el servidor real trace-mcp por stdio sin modificar configuracion MCP.

.DESCRIPTION
Lanza el ejecutable trace-mcp con --package y autorizaciones explicitas
(--allow-image / --allow-log), realiza el handshake MCP JSON-RPC por lineas y
consulta las cuatro herramientas documentadas:
  trace_summary, trace_steps, trace_reproduction_plan y trace_evidence.
No abre ventanas, no usa red ni escritorio, no lee ni escribe configuracion MCP
y no llama a ningun modelo. Solo escribe archivos si se indica -JsonOutputDirectory.

Codigos de salida:
  0 = todas las consultas MCP respondieron sin error.
  1 = fallo de arranque, protocolo o herramienta.
  2 = uso incorrecto o ejecutable/paquete ausente.

Ejemplo:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\query-trace-mcp.ps1 `
    -Package C:\corrida\incident\trace-incident-TRACE-... `
    -AllowImage captura-01 -AllowImage captura-02
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Package,
    [string]$TraceMcp = '',
    [string[]]$AllowImage = @(),
    [string[]]$AllowLog = @(),
    [string]$JsonOutputDirectory = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

function Quote-WinArg {
    param([string]$Value)
    if ($null -eq $Value) { return '""' }
    if ($Value.Length -gt 0 -and $Value -notmatch '[\s"]') { return $Value }
    $escaped = $Value -replace '(\\*)"', '$1$1\"'
    $escaped = $escaped -replace '(\\+)$', '$1$1'
    return '"' + $escaped + '"'
}

function Fail-Usage {
    param([string]$Message, [int]$Code = 2)
    Write-Host "[INCONCLUSO] $Message"
    exit $Code
}

if ([string]::IsNullOrWhiteSpace($Package)) {
    Fail-Usage 'falta -Package.'
}
$packagePath = [IO.Path]::GetFullPath($Package)
if (-not (Test-Path -LiteralPath $packagePath -PathType Container)) {
    Fail-Usage "no existe el directorio de paquete: $packagePath"
}

if ([string]::IsNullOrWhiteSpace($TraceMcp)) {
    $repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
    $release = Join-Path $repoRoot 'crates\trace-mcp\target\release\trace-mcp.exe'
    $debug = Join-Path $repoRoot 'crates\trace-mcp\target\debug\trace-mcp.exe'
    if (Test-Path -LiteralPath $release -PathType Leaf) {
        $TraceMcp = $release
    } elseif (Test-Path -LiteralPath $debug -PathType Leaf) {
        $TraceMcp = $debug
    } else {
        Fail-Usage 'no se encontro trace-mcp.exe; compilalo con cargo build --manifest-path crates\trace-mcp\Cargo.toml --offline o pasa -TraceMcp.'
    }
}
$traceMcpPath = [IO.Path]::GetFullPath($TraceMcp)
if (-not (Test-Path -LiteralPath $traceMcpPath -PathType Leaf)) {
    Fail-Usage "no existe el ejecutable trace-mcp: $traceMcpPath"
}

$argList = New-Object System.Collections.Generic.List[string]
[void]$argList.Add('--package')
[void]$argList.Add($packagePath)
$imageList = New-Object System.Collections.Generic.List[string]
foreach ($rawImage in @($AllowImage)) {
    foreach ($image in @(([string]$rawImage) -split ',')) {
        $trimmedImage = $image.Trim()
        if (-not [string]::IsNullOrWhiteSpace($trimmedImage)) {
            $imageList.Add($trimmedImage)
            [void]$argList.Add('--allow-image')
            [void]$argList.Add($trimmedImage)
        }
    }
}
foreach ($rawLog in @($AllowLog)) {
    foreach ($log in @(([string]$rawLog) -split ',')) {
        $trimmedLog = $log.Trim()
        if (-not [string]::IsNullOrWhiteSpace($trimmedLog)) {
            [void]$argList.Add('--allow-log')
            [void]$argList.Add($trimmedLog)
        }
    }
}

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $traceMcpPath
$psi.Arguments = (($argList | ForEach-Object { Quote-WinArg $_ }) -join ' ')
$psi.UseShellExecute = $false
$psi.CreateNoWindow = $true
$psi.RedirectStandardInput = $true
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$psi.StandardOutputEncoding = New-Object System.Text.UTF8Encoding($false)
$psi.StandardErrorEncoding = New-Object System.Text.UTF8Encoding($false)
$psi.WorkingDirectory = (Get-Location).Path

$process = $null
$nextId = 1

function Send-Rpc {
    param($Message)
    $line = $Message | ConvertTo-Json -Depth 30 -Compress
    $process.StandardInput.WriteLine($line)
    $process.StandardInput.Flush()
}

function Read-RpcResponse {
    param([int]$Id, [int]$TimeoutMs = 15000)
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while ([DateTime]::UtcNow -lt $deadline) {
        $remaining = [int][Math]::Max(1, ($deadline - [DateTime]::UtcNow).TotalMilliseconds)
        $task = $process.StandardOutput.ReadLineAsync()
        if (-not $task.Wait($remaining)) {
            throw "timeout esperando respuesta MCP para id $Id"
        }
        $line = $task.Result
        if ($null -eq $line) {
            throw "stdout MCP cerrado antes de la respuesta id $Id"
        }
        $parsed = $line | ConvertFrom-Json
        if ($null -ne $parsed.PSObject.Properties['id'] -and $parsed.id -eq $Id) {
            return $parsed
        }
    }
    throw "timeout esperando respuesta MCP para id $Id"
}

function Invoke-McpRequest {
    param([string]$Method, $Params)
    $id = $nextId
    $script:nextId++
    $message = [ordered]@{
        jsonrpc = '2.0'
        id = $id
        method = $Method
        params = $Params
    }
    Send-Rpc $message
    $response = Read-RpcResponse -Id $id
    if ($null -ne $response.PSObject.Properties['error']) {
        $code = $response.error.code
        $messageText = $response.error.message
        throw "error JSON-RPC en $Method ($code): $messageText"
    }
    return $response
}

function Invoke-Tool {
    param([string]$Name, $Arguments)
    $response = Invoke-McpRequest -Method 'tools/call' -Params ([ordered]@{
        name = $Name
        arguments = $Arguments
    })
    $result = $response.result
    if ($null -eq $result -or $null -eq $result.PSObject.Properties['structuredContent']) {
        throw "respuesta sin structuredContent para $Name"
    }
    if ($result.PSObject.Properties['isError'] -and $result.isError -eq $true) {
        $code = 'unknown'
        if ($null -ne $result.structuredContent.error -and $null -ne $result.structuredContent.error.code) {
            $code = [string]$result.structuredContent.error.code
        }
        throw "herramienta $Name devolvio isError=true ($code)"
    }
    return $result
}

function Write-JsonEvidence {
    param([string]$FileName, $Value)
    if ([string]::IsNullOrWhiteSpace($JsonOutputDirectory)) { return }
    $directory = [IO.Path]::GetFullPath($JsonOutputDirectory)
    [void][IO.Directory]::CreateDirectory($directory)
    $path = Join-Path $directory $FileName
    $json = $Value | ConvertTo-Json -Depth 64
    [IO.File]::WriteAllText($path, $json + "`n", (New-Object System.Text.UTF8Encoding($false)))
}

try {
    $process = [System.Diagnostics.Process]::Start($psi)
    $init = Invoke-McpRequest -Method 'initialize' -Params ([ordered]@{
        protocolVersion = '2025-11-25'
        capabilities = @{}
        clientInfo = [ordered]@{ name = 'trace-jump-repro-query'; version = '0.1.0' }
    })
    Send-Rpc ([ordered]@{ jsonrpc = '2.0'; method = 'notifications/initialized' })

    $toolList = Invoke-McpRequest -Method 'tools/list' -Params @{}
    $toolNames = @($toolList.result.tools | ForEach-Object { [string]$_.name })
    Write-Host ("[trace-mcp] version={0} protocolo={1} herramientas={2}" -f $init.result.serverInfo.version, $init.result.protocolVersion, ($toolNames -join ','))

    $summaryResult = Invoke-Tool -Name 'trace_summary' -Arguments @{}
    $summary = $summaryResult.structuredContent
    Write-JsonEvidence 'summary.json' $summary
    $summaryLine = "schema={0} session={1} contrato={2} imagenes_autorizadas={3}/{4} logs_autorizados={5}/{6}" -f $summary.schema, $summary.package.session_id, $summary.package.contract_version, $summary.images.authorized, $summary.images.available, $summary.logs.authorized, $summary.logs.available
    Write-Host "[summary] $summaryLine"

    $stepsResult = Invoke-Tool -Name 'trace_steps' -Arguments ([ordered]@{ offset = 0; limit = 25 })
    $steps = $stepsResult.structuredContent
    Write-JsonEvidence 'steps.json' $steps
    $clickCount = @($steps.steps | Where-Object { $_.source.kind -eq 'click' }).Count
    $automatableCount = @($steps.steps | Where-Object { $_.status -eq 'automatable' }).Count
    Write-Host ("[steps] schema={0} devueltos={1} total_filtrado={2} hay_mas={3} clics={4} pasos_automatizables={5}" -f $steps.schema, $steps.returned, $steps.filtered_total, $steps.has_more, $clickCount, $automatableCount)

    $planOverviewResult = Invoke-Tool -Name 'trace_reproduction_plan' -Arguments ([ordered]@{ section = 'overview' })
    $planOverview = $planOverviewResult.structuredContent
    Write-JsonEvidence 'plan-overview.json' $planOverview
    $overviewPlan = $planOverview.plan
    Write-Host ("[plan overview] schema={0} plan_schema={1} modo={2} auto_execute={3} requiere_autorizacion={4} plan_completo={5} pasos_incluidos={6}" -f $planOverview.schema, $overviewPlan.schema, $overviewPlan.execution.mode, $overviewPlan.execution.auto_execute, $overviewPlan.execution.requires_human_authorization, $overviewPlan.plan_complete, $overviewPlan.source_steps_included)

    $planStepsResult = Invoke-Tool -Name 'trace_reproduction_plan' -Arguments ([ordered]@{ section = 'steps'; offset = 0; limit = 25 })
    $planSteps = $planStepsResult.structuredContent
    Write-JsonEvidence 'plan-steps.json' $planSteps
    Write-Host ("[plan steps] schema={0} devueltos={1} total={2} hay_mas={3}" -f $planSteps.schema, $planSteps.pagination.returned, $planSteps.pagination.total, $planSteps.pagination.has_more)

    $eventResult = Invoke-Tool -Name 'trace_evidence' -Arguments ([ordered]@{ evidence_id = 'event:step-000003' })
    $event = $eventResult.structuredContent
    Write-JsonEvidence 'evidence-step-000003.json' $event
    $eventKind = $event.step.source.kind
    $controlName = $null
    if ($null -ne $event.step.preferred_uia_locator -and $null -ne $event.step.preferred_uia_locator.name) {
        $controlName = $event.step.preferred_uia_locator.name.text
    }
    Write-Host ("[evidence event:step-000003] kind={0} bug_marked={1} control={2}" -f $eventKind, $event.step.source.bug_marked, $controlName)

    if ($imageList.Count -gt 0) {
        $firstImage = $imageList[0]
        $imageResult = Invoke-Tool -Name 'trace_evidence' -Arguments ([ordered]@{ evidence_id = "image:$firstImage" })
        $image = $imageResult.structuredContent
        Write-JsonEvidence 'evidence-first-image.json' $image
        $inlineText = 'no'
        if ($null -ne $image.image.PSObject.Properties['inline_payload_included'] -and $image.image.inline_payload_included -eq $true) {
            $inlineText = 'si'
        }
        Write-Host ("[evidence image:{0}] kind={1} bytes={2} inline={3}" -f $firstImage, $image.kind, $image.image.bytes, $inlineText)
    }

    $process.StandardInput.Close()
    if (-not $process.WaitForExit(10000)) {
        throw 'trace-mcp no termino al cerrar stdin'
    }
    $stderrText = $process.StandardError.ReadToEnd()
    if ($process.ExitCode -ne 0) {
        throw "trace-mcp termino con codigo $($process.ExitCode): $stderrText"
    }
    Write-Host '[EXITO] consultas trace-mcp completadas sin errores.'
    exit 0
} catch {
    $detail = $_.Exception.Message
    if ($null -ne $process) {
        try {
            if ($process.HasExited) {
                $stderrDetail = $process.StandardError.ReadToEnd().Trim()
                if (-not [string]::IsNullOrWhiteSpace($stderrDetail)) {
                    $detail = "$detail :: stderr=$stderrDetail"
                }
            }
        } catch {
        }
    }
    Write-Host ("[FALLO] {0}" -f $detail)
    exit 1
} finally {
    if ($null -ne $process) {
        try {
            if (-not $process.HasExited) {
                $process.Kill()
                [void]$process.WaitForExit(3000)
            }
        } catch {
        }
        $process.Dispose()
    }
}
