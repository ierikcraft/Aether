# Aether

Aether es un núcleo de sistema operativo para PC x86_64, escrito desde cero en Rust (`no_std`, sin
dependencias externas). Es el kernel de OrbytOS, publicado por separado para que cualquiera pueda
estudiarlo, cambiarlo o crear un sistema operativo encima.

Arranca por UEFI, pone en marcha el equipo y da el control a una consola pequeña. Esa consola es la
parte que sustituyes por tu propio sistema.

La lista de controladores y lo que está probado está en el [README en inglés](README.md).

## Qué no es

- No es Linux ni ejecuta programas de Linux: no tiene llamadas POSIX. Sí carga ejecutables
  ELF estáticos hechos para él.
- No ha pasado ninguna auditoría. No confíes secretos reales a su cifrado ni a su TLS.
- El sistema de archivos vive en memoria. Solo `/Users` y `/Applications` van al disco, al pedirlo.

## Compilar y arrancar

Hacen falta Rust 1.99 o posterior y Python 3.

```sh
rustup target add x86_64-unknown-uefi
cargo build --release
python tools/make_image.py
VBoxManage convertfromraw build/aether.img build/aether.vdi
```

Crea en VirtualBox una máquina con EFI activado y conecta el disco a un controlador SATA. La consola
usa el teclado (distribución US; `layout es` la cambia) y el primer puerto serie. Escribe `help`.

## Licencia

GPL-2.0-only, la misma que Linux: consulta [LICENSE](LICENSE). Quien distribuya una versión
modificada debe publicar su código con la misma licencia. Las partes de terceros están en
[CREDITS.md](CREDITS.md).
