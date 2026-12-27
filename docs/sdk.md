# FairVerity SDK

The native SDK embeds the default movement validator in an authoritative game server. Create one validator per player session and submit authoritative world positions with monotonically increasing server time in milliseconds. The default speed threshold is 8 world units per second. Convert coordinates into a consistent scale before calling the SDK. Use the returned risk and rule flags for human review.

## C ABI

Build the shared library with Rust 1.89 or newer. Include [`fairverity.h`](../include/fairverity.h) from C or C++.

```sh
cargo build --locked --lib
```

Use `libfairverity.so` on Linux, `fairverity.dll` on Windows or `libfairverity.dylib` on macOS, built for the host process architecture. Check `fairverity_abi_version()` against `FAIRVERITY_ABI_VERSION` before creating a session. Each call to `fairverity_validator_observe` takes a `uint64_t` tick and three `double` coordinates. A successful call returns an owned report handle. Read it with `fairverity_report_view` to get risk in `0..100` and a null-terminated UTF-8 JSON array of strings.

Free each report with `fairverity_report_free` and each validator with `fairverity_validator_free`. The report owns the JSON string, so consume or copy the string before freeing the report. A report can outlive its validator. Keep handles alive through all calls and release each handle once. The validator serializes concurrent calls. Submit samples for a given player in server-tick order and synchronize destruction with observation calls.

| Status | Meaning |
| --- | --- |
| `FAIRVERITY_OK` (`0`) | Completed successfully |
| `FAIRVERITY_INVALID_ARGUMENT` (`1`) | A required pointer was null |
| `FAIRVERITY_INTERNAL_ERROR` (`2`) | The native operation failed |

ABI 1 exposes default movement observations. Use the Rust API for configuration, game state such as trusted relocations and administrative reports. The SDK expects valid handles and output pointers from the calling process. Keep the native library and caller in the same process and use a shared library from a trusted build.

### Run the C simulation

From the repository root on Linux, build and link the simulation against the actual shared library. It prints five JSON reports and exits successfully when the initial and unconfirmed samples have zero risk and the final sample has a confirmed speed flag.

```sh
cargo build --locked --lib
cc -std=c11 -Wall -Wextra -Werror -pedantic -Iinclude examples/simulate.c \
  -Ltarget/debug -lfairverity -Wl,-rpath,'$ORIGIN/debug' -o target/fairverity-sim
./target/fairverity-sim
```

## Unity C#

Use Unity 2022.3 or later with the .NET Standard 2.1 API compatibility level. Copy [`MovementValidator.cs`](../sdk/unity/MovementValidator.cs) into the server project and place the matching native library under `Assets/Plugins`. Set the plugin import platform and CPU architecture to match your Editor or Player. [Unity native plug-ins](https://docs.unity3d.com/2022.3/Documentation/Manual/NativePlugins.html)

Create one `FairVerity.MovementValidator` per player session, call `Observe(serverTickMs, worldPosition)` and dispose it when the session ends. The result exposes `Risk` and `Flags` as managed data. To run the synthetic example, also copy [`MovementSample.cs`](../sdk/unity/MovementSample.cs), attach it to a GameObject and check the Console in Play mode.

## Unreal C++

Copy [`FairVeritySdkSession.h`](../sdk/unreal/FairVeritySdkSession.h), [`FairVeritySdkSession.cpp`](../sdk/unreal/FairVeritySdkSession.cpp) and `fairverity.h` into your Unreal Engine 5 server module. Add `Json` to `PrivateDependencyModuleNames` in the module's `.Build.cs`. Stage the FairVerity library alongside the packaged server and pass its absolute deployment path. The adapter resolves the native exports at runtime and owns the library handle for the lifetime of the session. [Unreal third-party library integration](https://dev.epicgames.com/documentation/en-us/unreal-engine/integrating-third-party-libraries-into-unreal-engine)

```cpp
FString Error;
auto Session = FFairVeritySdkSession::Open(AbsoluteLibraryPath, Error);
if (!Session)
{
    UE_LOG(LogTemp, Error, TEXT("%s"), *Error);
    return;
}

FFairVerityMovementReport Report;
const FVector PositionInMetres = AuthoritativePositionInCentimetres / 100.0;
if (Session->Observe(ServerTickMs, PositionInMetres, Report, Error))
{
    UE_LOG(LogTemp, Log, TEXT("FairVerity risk %.2f"), Report.Risk);
}
else
{
    UE_LOG(LogTemp, Error, TEXT("%s"), *Error);
}
```

In a server integration, keep `Session` with the player session and pass ordered samples to `Observe`. `TUniquePtr` releases the validator and native library handle at the end of the session.

## Godot GDScript

The example builds a GDExtension for Godot 4.3 on Linux x86-64. It needs Godot, a C++17 compiler, CMake 3.20 or later and an initialized checkout of the `godot-cpp` `godot-4.3-stable` tag. [Godot GDExtension C++ example](https://docs.godotengine.org/en/4.3/tutorials/scripting/cpp/gdextension_cpp_example.html)

Set `GODOT_CPP_PATH` to the absolute path of your `godot-cpp` checkout. Run the following from the FairVerity repository root.

```sh
cargo build --locked --lib
cmake -S sdk/godot -B target/godot-build \
  -DCMAKE_BUILD_TYPE=Release -DGODOT_CPP_PATH="$GODOT_CPP_PATH" \
  -DFAIRVERITY_LIBRARY="$PWD/target/debug/libfairverity.so"
cmake --build target/godot-build --parallel 2
cmake --install target/godot-build --prefix "$PWD/target/godot-sample"
godot --headless --path target/godot-sample --script res://simulate.gd
```

For a Godot server project, copy `fairverity.gdextension` and the installed `bin/` files into its resource directory. Instantiate `FairVerityMovementValidator` once per session and call `start()`. Pass a nonnegative GDScript integer timestamp in milliseconds and a `Vector3` to `observe()`. A success dictionary contains `status`, `risk` and `flags`. Read `status` before consuming the other fields. See [`simulate.gd`](../sdk/godot/simulate.gd) for the complete example.

## SDK tests

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --test ffi_abi
```

The tests compare C ABI reports with the Rust validator and cover session isolation, report lifetime, invalid arguments and synchronized use. The Linux C simulation also checks native symbol resolution, the C header and a complete sample run. Game engine execution requires the corresponding engine and its build tools.
