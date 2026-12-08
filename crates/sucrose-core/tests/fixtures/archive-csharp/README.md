# Archives written by the .NET writer

These two archives are written the way the C# app writes a theme archive
(`src/Shared/Sucrose.Shared.Zip/Extension/Zip.cs`, `Compress`): `System.IO.Compression.ZipFile.CreateFromDirectory`
with `CompressionLevel.SmallestSize` and `includeBaseDirectory: false`, so the theme's files sit at the root of the archive.
They prove that C#-written archives pass the Rust check and extract (D-007, FMT-04); the test is
`crates/sucrose-core/tests/archive_csharp.rs`.

| Archive | Size | Source |
|---|---|---|
| `showcase-sliding-clock.zip` | 628,050 bytes | the Showcase theme "Sliding Clock Black White-1" of this repository (`src/Bundle/Sucrose.Bundle/Showcase/`), a Web theme with an empty `SucroseStore.json` |
| `store-smallest.zip` | 65,701 bytes | the smallest non-adult theme of the public Sucrose store ("Workshop", key "Fenerbahce Bayragi-1", a YouTube theme), as the service's store install wrote it (the folder of `live_store_install_of_the_smallest_theme`, run on 2026-12-09), with its `SucroseStore.json` |

Both hold only public theme data (the title, description, author and contact address that the theme itself publishes); nothing
comes from a user's library or settings.

## How they were made

From a scratch folder under `target/`, with PowerShell 7.6.10 on .NET 10.0.15 (the C# app runs on a newer .NET; the writer API is the
same):

```powershell
[System.IO.Compression.ZipFile]::CreateFromDirectory('<theme folder>', '<archive>', [System.IO.Compression.CompressionLevel]::SmallestSize, $false)
```

The two theme folders were copied unchanged to `target/csharp-zip/showcase` and `target/csharp-zip/store` first. The real C# app's
own export and the Rust export imported by the C# app are proven in plan 05-54.
