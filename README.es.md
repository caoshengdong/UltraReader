<img src="share/ultrareader.svg" width="96" alt="">

# UltraReader

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md)

Un lector nativo de PDF y libros electrónicos para Linux. Abre **PDF, EPUB, MOBI / AZW3, FB2, Word (DOCX), ODT, HTML, Markdown, TXT y cómics CBZ / CBT**. No hace falta ninguna cuenta. La interfaz usa **Native Shell (NSH) y TSX**, sin Qt, Electron ni WebView.

![Inicio: libros en lectura con su progreso, el objetivo de lectura y los últimos añadidos](docs/img/es/home.webp)

<table>
  <tr>
    <td width="50%"><img src="docs/img/es/read-sepia.webp" alt="Dos páginas de un libro en papel sepia"><br>El papel del libro llega hasta los bordes de la ventana</td>
    <td width="50%"><img src="docs/img/es/read-dark.webp" alt="Dos páginas de un libro de noche"><br>Las mismas páginas de noche</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/es/player.webp" alt="El reproductor de lectura en voz alta, con la portada y el texto por frases"><br>Lectura en voz alta, frase a frase</td>
    <td width="50%"><img src="docs/img/es/columns.webp" alt="Un PDF a dos columnas con su índice en la barra lateral"><br>Un PDF a dos columnas con su índice</td>
  </tr>
</table>

## Funciones

- **Libros compuestos en páginas**: letra, tamaño, grosor, espaciado y márgenes, para todos los libros o para uno solo. Se buscan, seleccionan y resaltan igual que un PDF.
- **Inicio y biblioteca**: lo que estás leyendo, el objetivo diario, portadas, búsqueda, favoritos, listas y catálogos OPDS.
- **Lectura en voz alta**: texto por frases, capítulos, velocidad y temporizador. Con la voz del sistema, una de código abierto en tu ordenador o tu propia clave de MiniMax, ElevenLabs, Azure, CosyVoice y otros.
- **Para artículos**: lectura por columnas, vista previa de citas y figuras, dos lugares a la vez y salto al código LaTeX con SyncTeX.
- **Notas**: resaltado, subrayado, escritura a mano y notas adhesivas, exportables a Markdown, HTML, CSV o texto. El archivo original no cambia.
- **Pasar página sin tocar nada**: pellizca dos veces ante la cámara. El reconocimiento ocurre en tu ordenador.
- **Grafo de conocimiento del libro** (`k`): un modelo de lenguaje que tú conectas, también local con Ollama, lee capítulo a capítulo y enumera personas, lugares, hechos, cosas y sus relaciones. Cada entrada lleva una cita comprobada y conduce al pasaje.
- **Y además**: pestañas, paleta de comandos (Ctrl+K), diccionarios sin conexión, formularios, impresión, estadísticas, copia de seguridad y sincronización, catorce temas y diecinueve idiomas.

## Requisitos

Por ahora la aplicación es para **Linux**. El repositorio incluye PDFium y ONNX Runtime para x86-64.

- [Native Shell (NSH)](https://github.com/longbridge/nsh)
- Rust y Cargo, un compilador de C++20 y CMake 3.25 o posterior
- GTK4 y SDL3
- Una cámara, solo para los gestos

## Compilar e instalar

Aún no hay un paquete listo para instalar. Desde la raíz del repositorio:

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
nsh package nsh-app --target linux --icon share/ultrareader.svg
bin/install
```

Se instala en `~/.local`. Después ejecuta `ultrareader path/to/book.epub` o abre **UltraReader** desde el menú de aplicaciones.

## Privacidad

Los libros, los PDF y las imágenes de la cámara se procesan en tu ordenador y no se suben a internet. Solo si eliges una voz o un modelo en la nube se envían a ese servicio las frases que lee en voz alta o los capítulos que analiza. No abre libros con DRM.

## Licencia

[Licencia MIT](LICENSE). Los componentes y modelos de terceros conservan las suyas; consulta [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Las pruebas, todos los atajos, los gestos y la estructura del proyecto están en el [README en inglés](README.md). Este texto es una traducción automática; se agradecen las correcciones.
