<p align="center">
  <img src="app/assets/logo.png" alt="Logo de Awilmaka" width="140">
</p>

<h1 align="center">Awilmaka · Sticker Studio</h1>

<p align="center">
  Crea <b>stickers animados reales de WhatsApp</b> y <b>videos con audio</b> a partir de tus videos, imágenes y GIF.<br>
  Aplicación de escritorio nativa escrita en Rust para Windows, macOS y Linux.
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Español</b>
</p>

<p align="center">
  <a href="https://github.com/vgarcias/Awilmaka/releases/latest"><img alt="Última versión" src="https://img.shields.io/github/v/release/vgarcias/Awilmaka?include_prereleases&label=descargar"></a>
  <a href="https://github.com/vgarcias/Awilmaka/actions/workflows/release.yml"><img alt="Compilación" src="https://github.com/vgarcias/Awilmaka/actions/workflows/release.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="Licencia: MIT" src="https://img.shields.io/badge/licencia-MIT-blue.svg"></a>
</p>

![Pantalla de inicio de Awilmaka](docs/screenshots/home.png)

## Funciones

Awilmaka tiene tres formas de crear contenido y un editor:

| Módulo | Qué hace | Resultados |
|---|---|---|
| **Video a sticker** | Eliges un fragmento de un video y lo conviertes en sticker animado. El audio original se conserva en un MP4 aparte. | Sticker animado · Video con audio · Sonido de sticker |
| **Imagen + audio** | Da vida a una imagen fija con zoom, paneo, rebote, movimientos de cámara, fundidos, animaciones de entrada y salida y un **pulso sincronizado con el volumen del audio**. | Sticker animado · Video con audio · GIF animado |
| **GIF a sticker** | Convierte un GIF en sticker respetando sus fotogramas, la duración de cada uno y sus repeticiones. | Sticker animado · GIF animado · Video con audio |
| **Editor multimedia** | Recorte con línea de tiempo visual, velocidad, encuadre, relación de aspecto, tamaño, fps, repetición, volumen y perfil de optimización (*Máxima calidad*, *Equilibrado*, *Ligero*), con vista previa del resultado. | — |

Además:

- **Validación automática**: cada exportación se comprueba contra los requisitos oficiales de WhatsApp.
- **Ajuste automático de peso**: el sticker se vuelve a codificar con menos calidad o menos fps hasta pesar 500 KB o menos.
- **Paquetes de stickers**: genera `contents.json`, el icono de bandeja de 96×96 y los sonidos de sticker.
- **Exportaciones recientes**: un historial de tus conversiones con el resultado de su validación.
- **Arrastrar y soltar** en cualquier parte de la ventana, y temas claro y oscuro.
- **Exportación segura**: nunca reemplaza un archivo existente sin tu permiso, y si cancelas no quedan archivos a medias.
- **Privacidad**: todo se procesa en tu equipo. Awilmaka no sube archivos ni recopila datos.

### Sticker frente a video con audio

Un sticker de WhatsApp es un **WebP animado y nunca tiene sonido**. Si tu archivo tiene audio, Awilmaka lo conserva en un **video MP4** (H.264 + AAC), que se envía como video normal, o en un **sonido de sticker** aparte (`.opus`/`.m4a`).

| | Sticker animado | Video con audio |
|---|---|---|
| Formato | WebP, 512×512, fondo transparente | MP4 · H.264 + AAC |
| Límites | ≤ 500 KB · ≤ 10 s | 16 MB recomendado |
| Audio | No | Sí, sincronizado |

<details>
<summary>Requisitos de WhatsApp que verifica la aplicación (fuente: <a href="https://github.com/WhatsApp/stickers">github.com/WhatsApp/stickers</a>)</summary>

| Requisito | Valor |
|---|---|
| Formato del sticker | WebP (animado para stickers animados), **sin pista de audio** |
| Dimensiones | 512 × 512 exactos |
| Peso | ≤ 500 KB animado · ≤ 100 KB estático |
| Duración | ≤ 10 s · fotogramas ≥ 8 ms |
| Primer fotograma | Debe mostrar el sticker completo (WhatsApp se detiene en él) |
| Paquete | 3–30 stickers, sin mezclar animados y estáticos · icono PNG de 96×96 ≤ 50 KB |
| Sonido de sticker | Archivo aparte `.opus` (Ogg/Opus) o `.m4a` (AAC), ≤ 1 MB, ≤ 10 s, mono recomendado |

</details>

## Descarga

Descarga la última versión desde **[Releases](https://github.com/vgarcias/Awilmaka/releases/latest)**:

| Sistema | Archivo | Notas |
|---|---|---|
| Windows 10/11 (x64) | [⬇ Awilmaka-1.0.0-windows-x64-setup.exe](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-windows-x64-setup.exe) | Instalador. No requiere permisos de administrador. **Incluye FFmpeg.** |
| Windows (portable) | [⬇ Awilmaka-1.0.0-windows-x64-portable.zip](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-windows-x64-portable.zip) | Descomprime y ejecuta `awilmaka.exe`. **Incluye FFmpeg.** |
| macOS 11+ (Apple Silicon e Intel) | [⬇ Awilmaka-1.0.0-macos-universal.dmg](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-macos-universal.dmg) | Arrástrala a *Aplicaciones*. Requiere FFmpeg (ver abajo). |
| Linux (Debian/Ubuntu) | [⬇ Awilmaka-1.0.0-linux-amd64.deb](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-linux-amd64.deb) | `sudo apt install ./Awilmaka-1.0.0-linux-amd64.deb` (instala FFmpeg como dependencia). |
| Linux (otras distribuciones) | [⬇ Awilmaka-1.0.0-linux-x86_64.tar.gz](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-linux-x86_64.tar.gz) | Binario independiente. Requiere FFmpeg. |

Cada versión incluye un archivo [`SHA256SUMS.txt`](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/SHA256SUMS.txt) para verificar la descarga.

### FFmpeg

Awilmaka usa [FFmpeg](https://ffmpeg.org) como programa externo. Debe incluir `libwebp` y un codificador H.264, por ejemplo `libx264`.

- **Windows**: ya viene incluido, no hay que hacer nada.
- **macOS**: `brew install ffmpeg`
- **Linux**: `sudo apt install ffmpeg`, o el equivalente de tu distribución.

La aplicación busca FFmpeg en este orden: la carpeta indicada en **Configuración**, junto al ejecutable, en `ffmpeg/bin` junto al ejecutable y, por último, en el `PATH` del sistema.

### macOS: primera apertura

La aplicación no está notarizada por Apple. La primera vez, ábrela con **clic derecho → Abrir**. También puedes ejecutar:

```sh
xattr -dr com.apple.quarantine /Applications/Awilmaka.app
```

## Compilar desde el código

Requisitos: [Rust](https://rustup.rs) (versión estable) y FFmpeg en el `PATH` para ejecutarla.

```sh
git clone https://github.com/vgarcias/Awilmaka.git
cd Awilmaka/app
cargo build --release
./target/release/awilmaka
```

En Linux también necesitas las bibliotecas del sistema para la ventana y los diálogos de archivo:

```sh
sudo apt install libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
  libxrandr-dev libxi-dev libgl1-mesa-dev libgtk-3-dev pkg-config
```

### Línea de comandos

```
awilmaka [--page video|imagen|gif|editor|historial|config] [--tema claro|oscuro] [archivo…]
```

Los archivos que pases como argumento se abren directamente.

### Pruebas

```sh
cargo test                 # pruebas de aceptación y unitarias (requieren FFmpeg)
cargo test -- --ignored    # prueba con archivo grande (1080p, 2 min)
```

Las pruebas cubren: video → WebP; video con audio → MP4, comprobando que el audio sigue sincronizado; recorte y velocidad; imagen + audio → MP4/WebP/GIF; GIF → WebP conservando fotogramas y repeticiones; sonido Opus; archivos dañados; cancelación sin dejar archivos a medias; no sobrescribir; vista previa y paquetes.

## Arquitectura

```
app/src/
  lib.rs            motor independiente de la interfaz (crate `awilmaka`)
  whatsapp.rs       requisitos oficiales (fuente única de verdad)
  engine/
    mod.rs          localización de FFmpeg/FFprobe, capacidades, errores comprensibles
    probe.rs        análisis con FFprobe (rotación, audio, GIF/WebP)
    container.rs    lectores propios de GIF y WebP (fotogramas, tiempos, bucles, alfa)
    edit.rs         ajustes de edición y filtros (recorte, velocidad, encuadre, aspecto)
    animate.rs      animación de imagen en Rust (zoom, paneo, rebote, cámara, fundidos, pulso de audio)
    export.rs       perfiles independientes: StickerWebp, VideoMp4, Gif, StickerSound
    job.rs          ejecución con progreso, cancelación y temporales
    preview.rs      vistas previas del resultado, miniaturas y decodificación
    validate.rs     validación automática tras cada exportación
  config.rs         preferencias (JSON local)
  history.rs        historial de conversiones (JSON local)
  files.rs          tipos admitidos, apertura en el sistema, temporales
  pack.rs           paquete de stickers (contents.json, tray.png, sonidos)
  main.rs, ui/      interfaz egui
app/tests/engine.rs pruebas de aceptación con FFmpeg real
packaging/          instalador de Windows (Inno Setup), Info.plist de macOS, .desktop de Linux
```

**Decisiones de diseño**

- **FFmpeg como proceso externo** en lugar de enlazar `ffmpeg-next`: la aplicación compila igual en las tres plataformas sin cabeceras ni enlazado, y la licencia LGPL/GPL de FFmpeg queda separada. Si FFmpeg falla, la aplicación no se cierra, y cancelar un trabajo es simplemente terminar el proceso.
- **egui** en lugar de una interfaz web: todo en Rust, un solo binario y sin puente IPC.
- **Hilos estándar** en lugar de un runtime asíncrono: el trabajo son procesos hijos y tuberías, así que la interfaz nunca se bloquea.

## Publicar versiones (mantenedores)

El workflow [`release.yml`](.github/workflows/release.yml) genera todos los paquetes. Para publicar una versión:

```sh
git tag v1.0.0
git push origin v1.0.0
```

Si lo ejecutas a mano (*Run workflow*), genera los paquetes como artifacts sin publicar ninguna Release.

## Privacidad

Todo el procesamiento ocurre en tu equipo. Awilmaka solo guarda tus preferencias y el historial de conversiones en la carpeta de configuración local (`%APPDATA%\Awilmaka`, `~/Library/Application Support/Awilmaka` o `~/.config/Awilmaka`).

## Solicitar cambios

Este repositorio no acepta pull requests. Cualquier cambio, corrección o mejora debe solicitarse mediante un *issue*: [Abrir un issue](https://github.com/vgarcias/Awilmaka/issues/new).

## Licencia

Awilmaka se distribuye bajo la [Licencia MIT](LICENSE).

FFmpeg no forma parte de este código. Se usa como programa externo y conserva su propia licencia (LGPL/GPL, según la compilación). Los paquetes de Windows incluyen una compilación GPL de FFmpeg con su licencia y el enlace a su código fuente en la carpeta `ffmpeg/`.

WhatsApp es una marca de WhatsApp LLC. Awilmaka es un proyecto independiente, sin relación con WhatsApp ni con Meta.
