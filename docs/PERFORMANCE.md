# Open Architect performance on Windows

These measurements cover the [initial Rust port](https://github.com/bommerts/Open-3D-House-Designer/commit/14e1900ed08a61a8d130bf0509aa5df364c76368).
They predate the later safe Rust changes.

Both x64 release builds contain all 1,875 catalog items and their credits.
The C executable was built from [37d50d6](https://github.com/bommerts/Open-3D-House-Designer/commit/37d50d62586ddbc79de64eadf4985486b2baf43e)
before the port. The older executable with the smaller catalog was excluded.
The Rust build embeds compressed stock meshes and loads them on demand.

## Editing and rendering

Medians from eight runs per application on Windows 11 Pro (build 26300),
Ryzen 9 9950X3D, GeForce RTX 5090 (driver 32.0.16.2147). One warm-up per
EXE was discarded. Launch order alternated. Each process used a fresh
temporary profile on a private desktop and the same two-story plan with
30 stock objects. Changes are relative to C. Lower is better.

| Task | C | Rust | Change |
| --- | ---: | ---: | ---: |
| Launch through first plan paint | 601.31 ms | 569.58 ms | -5.3% |
| Reopen 12 times | 371.98 ms | 334.12 ms | -10.2% |
| Six edit and undo cycles | 365.82 ms | 329.16 ms | -10.0% |
| 48 plan zooms | 380.82 ms | 351.24 ms | -7.8% |
| First 3D view | 454.85 ms | 434.19 ms | -4.5% |
| 72 orbit commands | 1590.05 ms | 1152.86 ms | -27.5% |
| Full timed sequence | 3830.39 ms | 3323.34 ms | -13.2% |

Each cycle selects all objects, deletes, undoes, redoes and undoes again.
The harness waits for painting after commands. Timings include UI and
driver work and exclude idle waits, saves and PNG export. These are elapsed
times for this workflow. GPU frame rates were not measured. Both programs loaded
`nvoglv64.dll` and `opengl32.dll`. The separate offscreen regression tests
used GDI Generic. Plan and 3D canvases measured 776 x 664 and 776 x 632 pixels.

Each total is calculated before taking the median. Individual totals in ms
show the run-to-run variation. Rust finished sooner in 8 of 8 pairs.
The median change within a pair was -11.4%.

- C took 3058.73, 4428.65, 5314.22, 3401.22, 3710.02, 3962.18, 3950.77, 3537.02
- Rust took 2828.92, 3840.37, 2565.67, 2946.42, 3617.68, 3222.62, 3573.23, 3424.07

## Executable size and memory

| Metric | C | Rust | Change |
| --- | ---: | ---: | ---: |
| EXE bytes | 53,856,768 | 41,371,136 | -23.2% |
| Idle working set | 121.72 MiB | 97.48 MiB | -19.9% |
| Peak working set through orbit | 283.98 MiB | 252.97 MiB | -10.9% |
| Peak working set including exports | 375.96 MiB | 297.86 MiB | -20.8% |
| Idle private commit | 92.51 MiB | 68.75 MiB | -25.7% |
| Peak private commit through orbit | 348.65 MiB | 286.38 MiB | -17.9% |
| Peak private commit including exports | 431.24 MiB | 288.22 MiB | -33.2% |

The working set measures resident memory. Private commit includes memory
that can be paged out. The harness reads Windows process counters 500 ms
after the initial paint, after 3D navigation and after both exports. Peaks
are the process high-water marks at each stage. GPU video memory is excluded.

## Clean builds

| Build | Three timed builds in seconds | Median seconds |
| --- | ---: | ---: |
| C with Visual Studio MSBuild | 34.89 / 35.72 / 33.91 | 34.89 |
| C with Ninja | 4.89 / 5.48 / 4.72 | 4.89 |
| Rust with Cargo | 20.48 / 22.94 / 19.49 | 20.48 |

Cargo took 41.3% less time than the original Visual Studio
build and 318.8% more time than parallel Ninja. These were
clean builds of the application alone with 32 jobs available. Build order
rotated each round. Configuration, cleaning, tests and copying the finished
file were excluded. Resource packing and linking were included.

C used MSVC 19.52.37032 with CMake Release (`/O2 /Ob2 /MT`). The runtime
comparison used the Visual Studio build. Its executable code and resources
matched Ninja byte for byte. Rust used 1.99.1 for the MSVC
target, the static runtime and the checked-in Cargo release profile.

## Reproduce the runtime comparison

Build the C baseline in a separate folder. In the Rust checkout with
PowerShell 7, 64-bit Python and pywin32, run the following commands.

```powershell
.\build.ps1
python tools/benchmark.py 'C:\path\to\C\Open Architect.exe' '.\Open Architect.exe' --runs 8
```

The harness checks that undo restores the original drawing and compares
SHA-256 hashes of the saved plan, 3200 x 2400 plan PNG and 2048 x 1668
3D PNG. All runs matched. The original house and shell suites passed in
both editions. Rust passed 184,986 house checks, 22,745 shell checks
and two unit tests, including new coverage for catalog commands and long
drawing titles. These tests do not cover physical VR or printer hardware.
The hashes below identify this input and these outputs on the test machine.
Graphics drivers, display settings and fonts can affect the images.

| File | SHA-256 |
| --- | --- |
| Input | `e82060666095cd0195f97704ee73d64f371f57c14c62ea13693535115af78dc6` |
| Saved plan | `78199ea5697083fb383839a6b4341298f7d4a8b9a9b860c7b864f4061a6de6ba` |
| 2D PNG | `bd71c76fe14b32eb8d7a9ffa4957573b482f15b0d200afb13e20af6caecc5e32` |
| 3D PNG | `6aed3448c5d47b88ab6f2a257f8d7702f0188ababd66cdd4693e9bcc2cd918ec` |
