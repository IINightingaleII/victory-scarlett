# Optional launcher shortcuts

The player launcher is `Play-Scarlett.cmd` at the repository's root. Settings
come from the F1 menu (default Series S, ray tracing off, DLSS off).

The `.cmd` files in this folder force `-Console`, `-RayTracing` and/or `-DLSS`,
so those F1 rows do not apply when you start from here. Paths are relative to
this folder: they `cd` to the repository's root and call `..\play-scarlett.ps1`.
Desktop shortcuts that still point at the old root paths will not work; point
them at `Play-Scarlett.cmd` or at these new paths.