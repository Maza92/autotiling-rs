# autotiling-rs

Rust port of [nwg-piotr/autotiling](https://github.com/nwg-piotr/autotiling).

Automatic tiling for sway/i3. Switches split orientation based on window dimensions.

## Build

```sh
cargo build --release
```

Binary: `target/release/autotiling` (~1.2MB)

## Install

```sh
sudo cp target/release/autotiling /usr/local/bin/
```

## Usage

Add to `~/.config/sway/config`:

```
exec_always autotiling
```

### Options

```
-w, --workspaces <N>...     Restrict to workspaces
-o, --outputs <NAME>...     Restrict to outputs
-l, --limit <N>             Split depth limit (0=unlimited, 2=BSP-style)
    --splitratio <F>        Height/width ratio threshold (default: 1.0)
    --splitwidth <F>        Vertical split factor (default: 1.0)
    --splitheight <F>       Horizontal split factor (default: 1.0)
-e, --events <TYPE>...      Events to subscribe (default: window mode)
-d, --debug                 Debug output
```

### Examples

BSP-style layout (max 4 windows/workspace):

```
exec_always autotiling -l 2
```

Specific workspaces only:

```
exec_always autotiling -w 1 2 3
```

Golden ratio splits:

```
exec_always autotiling --splitratio 1.61
```

## Why Rust?

- **Performance**: Native binary, minimal overhead
- **Memory**: Lower footprint than Python interpreter
- **Deployment**: Single static binary, no runtime dependencies
- **Reliability**: Compile-time guarantees

## Differences from Python version

- Same autotiling logic and behavior
- Rewritten from scratch in Rust using `swayipc` crate
- Compatible with all original CLI flags
- Drop-in replacement

## Credits

Original Python implementation by [Piotr Miller](https://github.com/nwg-piotr) and contributors.
