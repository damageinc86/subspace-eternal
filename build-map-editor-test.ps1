# Build both local test executables without publishing or changing branches.
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $branch = git branch --show-current
    if ($LASTEXITCODE -ne 0 -or $branch -ne 'feature/map-editor-workspace') {
        throw 'Use the feature/map-editor-workspace checkout for this test build.'
    }
    cargo build --release --workspace --bins --example map_editor
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }
    Write-Host 'Build complete.'
    Write-Host 'Game:       target\release\subspace-reborn.exe'
    Write-Host 'Map Editor: target\release\examples\map_editor.exe'
} finally {
    Pop-Location
}
