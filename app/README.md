# Awilmaka · Sticker Studio

Aplicación de escritorio en Rust (eframe/egui) para crear **stickers animados reales de WhatsApp**
(WebP, sin audio) y **contenido audiovisual** listo para compartir (MP4 H.264 + AAC), además de GIF
y sonidos de sticker para paquetes.

## Requisitos de WhatsApp verificados (fuente: github.com/WhatsApp/stickers, 2026-12-11)

| Requisito | Valor |
|---|---|
| Formato del sticker | WebP (animado para stickers animados) — **sin pista de audio** |
| Dimensiones | 512 x 512 exactos |
| Peso | ≤ 500 KB animado · ≤ 100 KB estático |
| Duración | ≤ 10 s · fotogramas ≥ 8 ms |
| Primer fotograma | Debe mostrar el sticker completo (WhatsApp se detiene en él) |
| Paquete | 3–30 stickers, sin mezclar animados y estáticos · icono PNG 96x96 ≤ 50 KB |
| Sonido de sticker | Archivo aparte `.opus` (Ogg/Opus) o `.m4a` (AAC sin edit list), ≤ 1 MB, ≤ 10 s, mono recomendado, WhatsApp Android ≥ 2.26.48.10 |
| Video con audio | Se envía como video (MP4 H.264 + AAC), no como sticker |

Sin confirmar en documentación oficial: comportamiento de WhatsApp Escritorio/Web con sonidos de
sticker, frecuencia de fotogramas recomendada y límite exacto de tamaño de video (se usa 16 MB como
advertencia).

## Arquitectura

```
src/
  lib.rs            motor independiente de la interfaz (crate `awilmaka`)
  whatsapp.rs       requisitos oficiales (fuente única de verdad)
  engine/
    mod.rs          localización de FFmpeg/FFprobe/ffplay, capacidades, errores comprensibles
    probe.rs        análisis con FFprobe (+ rotación, audio, GIF/WebP)
    container.rs    lectores propios de GIF y WebP (fotogramas, tiempos, bucles, alfa)
    edit.rs         ajustes de edición y filtros (recorte, velocidad, encuadre, aspecto)
    animate.rs      animación de imagen en Rust (zoom, paneo, rebote, cámara, fundidos,
                    entradas/salidas, pulso sincronizado con el volumen del audio)
    export.rs       perfiles independientes: StickerWebp, VideoMp4, Gif, StickerSound
    job.rs          ejecución con progreso, cancelación y temporales
    preview.rs      vistas previas del resultado, miniaturas y decodificación de resultados
    validate.rs     validación automática tras cada exportación
  config.rs         preferencias (JSON local)
  history.rs        historial de conversiones (JSON local)
  files.rs          tipos admitidos, apertura en el sistema, temporales
  pack.rs           paquete de stickers (contents.json, tray.png, sonidos)
  main.rs, ui/      interfaz egui: Inicio, Video a sticker, Imagen + audio, GIF a sticker,
                    Editor multimedia, Exportaciones recientes, Configuración
tests/engine.rs     pruebas de aceptación con FFmpeg real
```

**Decisiones**

- **FFmpeg como proceso externo** en lugar de `ffmpeg-next`: compila igual en Windows, macOS y
  Linux sin cabeceras ni enlazado; separa la licencia LGPL/GPL de FFmpeg; un fallo de FFmpeg no
  cierra la app; cancelar es terminar el proceso. Se busca junto al ejecutable, en
  `ffmpeg/bin`, en la carpeta configurada o en el PATH.
- **egui** en lugar de Tauri + React: todo en Rust, un solo binario, sin capa web ni puente IPC.
- **Hilos estándar** en vez de Tokio: el trabajo es por procesos hijos y lectura de tuberías; no hace
  falta un runtime asíncrono. La interfaz nunca se bloquea.
- **Exportación segura**: se escribe un temporal en la carpeta destino y se renombra al terminar;
  nunca se reemplaza un archivo sin autorización; la cancelación borra el temporal.
- **Ajuste automático a 500 KB**: el sticker prueba calidad/fps de mayor a menor hasta cumplir.

## Uso

```
cargo build --release
awilmaka [--page video|imagen|gif|editor|historial|config] [archivo…] [--screenshot captura.png]
```

## Pruebas

```
cargo test                 # 12 pruebas de aceptación + unitarias (requiere FFmpeg)
cargo test -- --ignored    # archivo grande (1080p, 2 min)
```

Cubren: video sin audio → WebP; video con audio → MP4 conservando audio y sincronía; recorte y
velocidad; imagen + audio → MP4/WebP/GIF; GIF → WebP conservando 20 fotogramas y bucle; GIF → MP4
con y sin audio; sonido Opus; varias resoluciones; archivo dañado; cancelación sin residuos; no
sobrescribir; vista previa y paquete.

## Licencia

Awilmaka se distribuye bajo la [Licencia MIT](../LICENSE). FFmpeg no forma parte de este código: se
usa como programa externo y conserva su propia licencia (LGPL/GPL según la compilación); si lo
distribuyes junto a Awilmaka, incluye su licencia y el enlace a su código fuente.
