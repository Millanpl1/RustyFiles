# RustyFiles

**Explorador**: un explorador de archivos ligero para Windows, hecho en Rust por [Millanpl1](https://github.com/Millanpl1).

[**Descargar la última versión**](https://github.com/Millanpl1/RustyFiles/releases/latest) (`Explorador.exe`, no hay que instalar nada)

Crea, copia, mueve, renombra, borra, comprime y extrae. Borrar manda a la papelera; borrar para siempre pregunta antes. Nunca escribe encima de otro archivo sin avisar, y casi todo se deshace con Ctrl+Z y se rehace con Ctrl+Y.

Guarda un solo archivo, `%APPDATA%\Explorador\ajustes.txt`: tema, tamaño de la ventana y de los paneles, lo fijado a la izquierda y las pestañas abiertas. Para quitar la app del todo, desactiva primero «Usar siempre esta app» si la usas, y borra el `.exe` y esa carpeta.

## Lo principal

| Qué quieres | Cómo |
|---|---|
| Saber qué carpeta pesa más | Botón de las tres rayas, arriba a la derecha |
| Los archivos más grandes de una carpeta y todo lo de dentro | `⋯` → Archivos más grandes |
| Archivos repetidos | `⋯` → Buscar archivos repetidos → Elegir las copias |
| Ver una imagen en grande | Doble clic o Espacio. Rueda: zoom. Arrastrar: moverla. `R`: girar. `0`: ajustar |
| Miniaturas | Botón de cuadrícula o Ctrl+2; Ctrl+rueda cambia el tamaño |
| Comprimir o extraer un ZIP | Clic derecho |
| Cambiar el ancho de paneles, columnas y pestañas | Arrastra el borde. Dos clics lo devuelven a su sitio |
| Elegir columnas, separar en grupos o que una carpeta se vea siempre igual | Clic derecho en los títulos de la lista |
| Filtrar por tipo, fecha o tamaño | El embudo de la caja de filtrar, o escribe `tipo:foto`, `fecha:hoy`, `>100mb` |
| Buscar por lo que pone dentro de los archivos | Escribe `dentro:factura`. Mira textos y documentos de Office |
| Lo último que has tocado | Recientes, a la izquierda |
| Copiar o mover a otra carpeta sin ir a ella | Clic derecho → Copiar a… o Mover a… |
| Cambiar el nombre a muchos | Elígelos y F2. `*` es el nombre de antes, `?` el número, `viejo>nuevo` cambia una parte |
| Volver varios pasos | Clic derecho en ← o → |
| Todos los atajos | F1 |

## Usar siempre esta app

`⋯` → **Usar siempre esta app**. Desde entonces las carpetas se abren aquí: desde el escritorio, con Win+E o con «Mostrar en carpeta» de un navegador. Se desactiva en el mismo sitio y todo queda como estaba.

- Copia la app a `%LOCALAPPDATA%\Programs\Explorador`, para que mover o borrar la descarga no rompa nada.
- Anota la orden en el registro, solo para tu usuario: `HKCU\Software\Classes\Folder` y `HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}`. Lo que hubiera antes se guarda en `HKCU\Software\Explorador`.
- Siguen siendo de Windows: las ventanas de «Abrir» y «Guardar como» de cada programa, la Papelera, el Panel de control y lo que llame a `explorer.exe` directamente.
- Si algún día la app no abriera y quisieras quitarlo a mano: `reg delete HKCU\Software\Classes\Folder\shell\open\command /f`.

## Actualizaciones

La app mira al abrir, y cada seis horas, si hay una versión nueva publicada. Si la hay sale **Actualizar** arriba a la derecha. No baja nada hasta que lo pulsas; entonces comprueba que llegó entera (SHA-256), se cambia y se vuelve a abrir con tus pestañas.

Las versiones se publican aquí mismo, en [Releases](https://github.com/Millanpl1/RustyFiles/releases). Para sacar una: se sube el número en `Cargo.toml`, se cuenta lo que trae en `novedades.txt` y se pulsa **Run workflow** en [Actions → publicar](https://github.com/Millanpl1/RustyFiles/actions/workflows/publicar.yml). Se compila sola y se publica con dos archivos, `Explorador.exe` y `version.txt`:

```
version=0.4.1
archivo=Explorador.exe
tam=11765760
sha256=…
nuevo=Lo que trae, una línea por cosa
```

## Partes

- `ui/app.slint`: la ventana y sus animaciones. `ui/piezas.slint`: botones y cajas. `ui/visor.slint`: el visor. `ui/ayuda.slint`: los atajos. `ui/tema.slint`: colores.
- `src/main.rs`: pestañas, historial y lo que hace cada botón. `src/acciones.rs`: los menús y sus acciones.
- `src/archivos.rs`: copiar, mover, borrar y deshacer. `src/zips.rs`: comprimir y extraer.
- `src/medir.rs`: cuánto pesa cada carpeta, los más grandes y los repetidos.
- `src/carpeta.rs`: leer, ordenar y filtrar. `src/previa.rs`: vista previa. `src/foto.rs`: miniaturas y visor.
- `src/ventana.rs`: la barra única. `src/ayudante.rs`: lo que se le pide a Windows, en un proceso aparte que se cierra al terminar.
- `src/siempre.rs`: «Usar siempre esta app». `src/actualizar.rs`: las versiones nuevas. `src/papelera.rs`: sacar cosas de la papelera.
- `src/sistema.rs`: discos, carpetas y RAM. `src/ajustes.rs`: lo que se recuerda. `src/iconos.rs`: los iconos.
- `src/pruebas.rs`: maneja la ventana entera sola, y un «mono» que aprieta todo al azar.

## Animaciones

Usan los resortes de Slint (`spring(rebote)`), el mismo modelo que Motion. Las filas comparten un solo reloj, así que en reposo no gastan nada. Si Windows tiene desactivados los efectos de animación, la app también los quita.

## Probar

`cargo test`. Con `EXPLORADOR_MONO=5000` el mono da más pasos, con `EXPLORADOR_SEMILLA=1` cambia lo que hace y con `EXPLORADOR_RAROS=carpeta` pasa por esos archivos. `EXPLORADOR_PARTES=medidas,novedades` corre solo esas partes.

En cada cambio, GitHub corre las pruebas en un Windows de verdad y maneja allí la app con ratón y teclado (`pruebas/windows.ps1`).

## Compilar

En Windows: `cargo build --release`. Desde Linux: `cargo build --release --target x86_64-pc-windows-gnu`.

Con `EXPLORADOR_REPO=usuario/repositorio` al compilar, las actualizaciones se buscan en otro repositorio.

## Licencia

© 2026 Millanpl1. Todos los derechos reservados. Puedes descargarla y usarla gratis; lo demás está en [LICENSE](LICENSE).

[![Hecho con Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
