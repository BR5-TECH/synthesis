# Remote service build

**Spec code:** `RNB`
**HLD:** RE-5

## Intent
The build of the `synthesis-host` program of `../core/RNV-remote-environments.md` for each host that it supports. The program holds the same backend as the desktop application, so the build must not bring a window system to a server. Out of scope: the desktop bundles, which are `TSK-taskfile.md`'s.

## Functional requirements
1. **RNB-FR-CRTE** The crate `host/` builds the program from the library crate of the application. It has a workspace and a lockfile of its own.
2. **RNB-FR-FEAT** The library crate has the feature `desktop`, which is on by default. It holds the menus, the windows, the native dialogs, and the notifications of the operating system. The program is built with it off.
3. **RNB-FR-STUB** The workspace of `host/` replaces the crates of GTK and WebKitGTK with crates that hold only their type names. The desktop build uses the original crates.
4. **RNB-FR-LINK** The Linux program links only libraries that each supported distribution has: the C library, the math library, and the compiler support library. It works with glibc 2.35 and later. A check of the build fails for another library.
5. **RNB-FR-ONNX** The ONNX Runtime library is a file beside the program and is loaded at use. Where it does not load, semantic search and automatic voice detection report themselves as not available, and all else works. `synthesis-host check` loads the library with a model, looks for the runtime of RNB-FR-SBOX, says which one works, and fails where one does not.
6. **RNB-FR-SBOX** The Microsandbox runtime is an archive beside the program, and not a part of it as in the desktop application. Its version is the one of the crate.
7. **RNB-FR-TASK** `task build:host` builds the program for the computer that runs it. `task build:host:linux` builds it for Linux in Docker, for x86_64 or arm64. Each one makes the package in `host/dist`, where a development build of the desktop application finds it.
8. **RNB-FR-RLSE** The publication of a release builds the package for each of the 4 hosts and adds the packages and their SHA-256 sums to the release, all of them or none. Each package that has the libraries must pass `synthesis-host check` on its own system first. The package of macOS on x86_64 holds the program alone, because no ONNX Runtime and no Microsandbox runtime is released for it.
9. **RNB-FR-CICK** The pipeline of a pull request compiles the program for Linux, runs its tests, and makes the check of RNB-FR-LINK.
10. **RNB-FR-BLID** The library crate makes the build id of `../core/RNC-remote-connection.md` RNC-FR-BLDI from its source files, its embedded resources, and its lockfile. Two builds of the same files have the same id, on each platform.
