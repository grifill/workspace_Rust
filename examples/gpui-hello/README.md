# Project with gpui-kit
____

## Install platform build tools

```
sudo apt update
sudo apt install -y gcc g++ clang libwebkit2gtk-4.1-dev libx11-xcb-dev \
  libssl-dev libzstd-dev libasound2-dev
```

```
sudo apt install build-essential pkg-config libfreetype6-dev \
  libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \ 
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \ 
  vulkan-validationlayers libvulkan1 libvulkan-dev
```

## Build

```bash
    cd /examples/gpui-hello
    cargo build
```
____

## Description
