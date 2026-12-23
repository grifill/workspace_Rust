# Project with gpui-kit
____

## Install platform build tools

```
sudo apt update
sudo apt install -y gcc g++ clang libfontconfig-dev libwayland-dev \
  libwebkit2gtk-4.1-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libx11-xcb-dev libssl-dev libzstd-dev libasound2-dev \
  vulkan-validationlayers libvulkan1 libvulkan-dev 
```  

```
sudo apt install build-essential pkg-config libfreetype6-dev \
  libfontconfig1-dev libxcb1-dev libxcb-render0-dev \
  libxcb-shape0-dev libxcb-xfixes0-dev
```

## Build

```bash
    cd /examples/gpui-hello
    cargo build
```

## Offline Build

```bash
cargo vendor
```

Create .cargo folder and config.toml file:

```
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
```

```bash
cargo build --release --offline
```

or (in ./cargo/config.toml)

```
[net]
offline = true
```
____

## Description
