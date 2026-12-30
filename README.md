# Out of Bounds

Un sandbox de supervivencia en tiempo real para la terminal de Linux. Empiezas con las manos vacías en una pradera. Puedes vivir de la caza y los cultivos, tender puentes, levantar una casa o llevar un pico de hierro y un puñado de antorchas a las cuevas. El mundo sigue el ciclo de día y noche y admite varios jugadores en la misma red.

La vista cenital usa sprites de 8 × 8, iluminación RGB, sombras y una cámara con margen. Hay praderas, bosques, desiertos, montañas, ríos, lagos y mazmorras independientes. El catálogo inicial reúne 49 objetos, 26 bloques, 39 recetas y ocho especies de criaturas.

## Compilar y jugar

Necesitas Linux, un compilador Rust reciente con Cargo, un enlazador de sistema y una terminal con UTF-8, True Color y el carácter `▀`. Se ha compilado con Rust 1.96.1 en Fedora. Se recomienda Kitty, una fuente monoespaciada y una ventana de al menos 110 × 36 celdas. El mínimo del cliente es 64 × 24. Las partidas locales usan TCP en la interfaz de loopback.

En Fedora, si te faltan el compilador o la terminal, los paquetes son `rust`, `cargo`, `gcc` y `kitty`. Puedes instalarlos con `sudo dnf install rust cargo gcc kitty`. Para desarrollo también son útiles `rustfmt` y `clippy`. Cargo descarga las dependencias de Rust en la primera compilación.

Desde el directorio del proyecto ejecuta

```sh
cargo build --release --workspace
./target/release/out-of-bounds
```

También puedes utilizar `cargo run --release`. El binario lleva dentro el catálogo y los sprites. Los ajustes y las partidas se leen y escriben **en el directorio desde el que lo ejecutas**. Si cambias de directorio, verás otra lista de mundos.

## Demo sin guardado

Después de compilar en modo `release`, puedes entrar directamente en un mundo nuevo desde la raíz del proyecto.

```sh
./game --demo
```

`game` es un enlace a `target/release/out-of-bounds`. También puedes usar `cargo run --release -- --demo`. Cada ejecución genera otra semilla y usa los controles predeterminados. La partida solo existe en memoria. La demo no lee ni escribe mundos ni ajustes. Pulsa **Esc** y luego **Q** para cerrar el programa y descartar el progreso.

## Primera partida

1. Elige **Un jugador → Crear mundo**. Escribe el nombre y pulsa Intro. Se admiten letras, números, guion y guion bajo, hasta 32 bytes. Pulsa ↓ para dejar la semilla aleatoria, o Intro para escribir una semilla decimal entera sin signo de 64 bits. Confirma **Crear y jugar**.
2. Avanza una casilla a la derecha con D. Apunta al árbol de arriba a la derecha en `(3, -1)`. Haz clic izquierdo una vez y espera 1,8 segundos sin moverte. Con teclado, desde `(1, 0)` pulsa X, →, →, ↑ y Espacio. Llegan cinco unidades de madera a tu mochila. Si te mueves o cambias de herramienta se interrumpe el trabajo.
3. Pulsa C e Intro para fabricar el pico de madera. Con las tres unidades restantes puedes fabricar la mesa de trabajo. Esc vuelve al mundo. Selecciona la mesa en la barra y colócala con clic derecho o V en una casilla vacía cercana.
4. Encontrarás rocas al oeste, por ejemplo en `(-3, 1)`. Equipa el pico. Consigue más madera y piedra y fabrica un pico de piedra junto a la mesa. Las recetas en verde tienen materiales y estación disponibles. Los números de ingredientes indican existencias y cantidad necesaria.
5. Hay hierro en `(0, -4)` y carbón en `(1, -4)`. El hierro requiere pico de piedra. Fabrica un horno, colócalo y elige la receta de lingotes junto a él. El horno consume dos unidades de hierro bruto y una de carbón. Tras unos cinco segundos aparecen dos lingotes sobre el horno. Apunta y pulsa F para recogerlos.
6. Lleva un pico de hierro para extraer cristal abisal. La primera entrada está al este en `(12, 0)`. Usa F para entrar. En la sala de llegada, X y F permiten volver si estás sobre la salida. Otras entradas del mundo conducen a cuevas distintas. Coloca antorchas para ver vetas, criaturas y objetos a tu alrededor.

## Controles predeterminados

| Control | Acción |
|---|---|
| WASD | Caminar y orientar la selección |
| Y, U, B, N | Diagonales noroeste, noreste, suroeste y sureste |
| Flechas / X | Mover el objetivo / centrarlo en tus pies |
| Espacio / clic izquierdo | Golpear, disparar o iniciar la recolección |
| V / clic derecho | Colocar el objeto seleccionado o arar con una azada |
| F / clic derecho sobre un objeto | Usar, abrir, recoger, cosechar, entrar o salir |
| 1–9, rueda o clic en la barra | Seleccionar un hueco rápido |
| E / C | Mochila / fabricación |
| R / G / Q | Comer / recoger a tus pies / soltar una unidad |
| M | Mapa de la zona actual. Flechas para desplazarlo e Inicio para volver al jugador |
| T | Chat. Intro envía y Esc cancela |
| + o = / - | Acercar / alejar |
| Esc | Cerrar panel o abrir pausa |
| Intro / Q en pausa | Continuar / guardar la partida local y volver al menú |
| Intro en la pantalla de muerte | Reaparecer |
| Ctrl+C | Cerrar el proceso. El servidor local guarda al terminar |

En Kitty puedes mantener pulsadas dos direcciones. En otras terminales el movimiento depende de la repetición de teclas. La marca dorada señala la casilla de acción. El alcance normal es de 2,4 casillas y hace falta línea de visión. El minimapa ocupa la esquina superior derecha. En el mapa grande el punto blanco indica tu posición, el dorado el centro de la consulta y el rojo la última muerte en esa zona.

**Mochila y cofres.** Los primeros nueve huecos son la barra rápida. Usa flechas e Intro o clic izquierdo para elegir origen y destino. H o clic derecho en el origen toma media pila, redondeando hacia arriba. Puedes combinar pilas, intercambiarlas o llevar un casco y una coraza a los dos huecos de equipo. Con un cofre abierto, sus 27 huecos aparecen debajo. Las cifras amarillas de las herramientas indican usos restantes. Q suelta una unidad de tu mochila o equipo.

**Fabricación.** Pulsa **/** o **Tab**, o haz clic en la barra de búsqueda. Escribe parte del nombre para filtrar las recetas. Por ejemplo, `pico hierro` encuentra el pico de hierro. Esc quita el filtro y otra pulsación cierra el menú. Usa ↑ y ↓, Re Pág y Av Pág o la rueda. Intro fabrica la receta activa. Un clic selecciona una receta y otro sobre la seleccionada la fabrica. F sobre una estación abre el menú cerca de sus recetas. Las estaciones funcionan mientras estén al alcance. Si hay un producto encima, F lo recoge primero.

## Sobrevivir y construir

- El ciclo completo dura 12 minutos por defecto. El hambre baja un punto cada diez segundos. Con al menos 65 de comida recuperas dos de vida cada cinco segundos. Sin comida pierdes cinco de vida en ese mismo intervalo.
- Recoge bayas, caza ovejas y conejos, cocina carne en una hoguera o prepara pan. Usa una azada en suelo libre, coloca semillas y espera unos 100 segundos. Cosecha el trigo con F. Las semillas salen de la hierba, las zarzas y el trigo.
- Las hachas aceleran la tala, las palas levantan suelos y los picos abren rocas y vetas. La progresión es madera, piedra, hierro y cristal. Para combatir selecciona una espada o un arco con flechas en la mochila. Apunta a la casilla del enemigo. Las flechas tardan en llegar y los obstáculos las detienen.
- Los tablones permiten cruzar el agua. Sobre un suelo puedes colocar un muro, puerta, valla, mesa, cofre, horno, cama, antorcha u hoguera. Usa F para abrir y cerrar puertas. Para desmontar, golpea primero lo que haya encima del suelo. Vacía los cofres antes si quieres elegir dónde guardar su contenido.
- **Dormir.** Apunta a una cama y pulsa F o haz clic derecho. Siempre fija tu punto de reaparición. En la superficie, desde las 18:00 hasta antes de las 06:00, también saltas a las 08:00 de la mañana. El salto de hora mantiene los plazos del hambre, los cultivos, los hornos y el combate.
- En multijugador tienen que acostarse todos los jugadores vivos y conectados que estén en la superficie. Puedes levantarte moviéndote o usando de nuevo la cama. Si recibes daño o pierdes el acceso a la cama, se cancela tu descanso. En las mazmorras la cama solo fija la reaparición.
- Al morir, todo el equipo e inventario queda en el lugar de la muerte. Vuelve y pasa por encima de los objetos o usa F. Otro jugador también puede recogerlos.
- Puedes ver y alumbrar lo que hay detrás de árboles, rocas, vetas de superficie y hornos. Siguen bloqueando el paso y las flechas. Los muros, puertas cerradas y paredes de cueva bloquean la vista y la luz.
- Las antorchas amplían tu campo de visión. Puedes ver enemigos, árboles y botín en las casillas que iluminan, aunque una pared te tape la vista. Los muros y otros obstáculos opacos bloquean la visión desde la antorcha. La silueta de una cueva permanece visible en la penumbra. Recuerdas el aspecto de las construcciones que colocaste o viste, incluso al doblar una esquina. Necesitas visión directa para interactuar con ellas. El mapa recuerda el terreno que alcanzaste a ver.

## Guardado y carga

En **Un jugador** o **Alojar en LAN** selecciona un nombre existente. El progreso personal se identifica por el nombre del jugador. Vuelve a utilizar el mismo para recuperar tu personaje. El servidor guarda cada 45 segundos y en el cierre normal. En una partida local Esc pausa la simulación. La mochila y las recetas mantienen el tiempo en marcha.

Cada mundo ocupa `saves/NOMBRE.json`, con su semilla, reloj, reglas, cambios, objetos, criaturas, jugadores y mapas. El archivo vecino `.lock` impide abrir dos veces la misma partida. Puede permanecer después del cierre. Para hacer una copia, detén el servidor y copia el JSON. No edites un mundo en ejecución.

## Jugar en LAN

Usa la misma compilación y **nombres de jugador diferentes**. Puedes elegirlos en Configuración.

- **Alojar en LAN** abre un mundo nuevo o guardado. Configura el puerto TCP, la clave opcional y el PvP. Al confirmar, tu cliente entra automáticamente. Al volver al menú termina ese servidor.
- **Buscar en LAN** envía consultas UDP por el puerto 42618. El asterisco indica que la partida pide clave. Elige el servidor y confirma tu nombre y la clave en el formulario.
- **Conexión directa** admite, por ejemplo, `192.168.1.25:42617` o `equipo.local:42617`. Si el descubrimiento está bloqueado o varios servidores comparten máquina, usa esta opción. La red debe permitir el tráfico TCP al puerto elegido.
- La pausa de cada cliente deja en marcha la partida LAN. Puedes desconectarte y volver utilizando el mismo nombre mientras el servidor siga activo.

### Servidor dedicado

Para mantener el mundo activo al cerrar el cliente, inicia un proceso independiente desde el directorio de las partidas.

```sh
./target/release/out-of-bounds --server Valle --bind 0.0.0.0:42617 --seed 123
```

`--server Valle` basta con los valores por defecto. La semilla se aplica al crear el mundo. Añade `--pvp` para activar daño entre jugadores. El servidor lee la clave opcional de la variable de entorno `OUT_OF_BOUNDS_PASSWORD`. Cierra con Ctrl+C o SIGTERM para guardar. Los clientes pueden entrar y salir sin detener el proceso.

**Úsalo solo en redes locales de confianza.** El protocolo transmite chat, nombre y contraseña en claro. La clave es común y cualquiera que conozca el nombre de un jugador desconectado puede usar su personaje. El servidor admite hasta 16 conexiones. Para escuchar solo en el propio equipo usa `--bind 127.0.0.1:42617`. Antes de abrirlo a Internet harían falta cifrado autenticado, identidad individual, controles de admisión y una revisión del protocolo y sus límites.

## Configuración y límites

- El cliente crea `settings.json` al arrancar. Configuración permite editar nombre, FPS (5–120), zoom (2, 4, 6, 8, 10 o 12 píxeles por casilla), margen de cámara (0–10 casillas), puerto y PvP. Elige el campo, pulsa Intro, escribe el nuevo valor completo y confirma con Intro.
- Con el juego cerrado edita `keys` en ese archivo para cambiar las teclas de juego. Por ejemplo, intercambia los valores de `bag` y `craft`. Usa letras minúsculas o nombres como `Left`, `Esc` y `Enter`. Evita asignaciones duplicadas. Los controles de los formularios y los botones del ratón son fijos.
- El catálogo, los sprites, las reglas de supervivencia y la generación se encuentran en [assets](assets/). Tras editarlos recompila. Las partidas existentes conservan las reglas y parámetros de generación con los que nacieron.
- Con zoom mínimo en ventanas muy grandes pueden quedar márgenes vacíos por el límite de área sincronizada. El historial de exploración y las modificaciones crecen con el uso. La escritura completa de mundos grandes puede causar pausas.
- El descubrimiento entre máquinas y la experiencia en una ventana real de Kitty quedan pendientes de prueba manual. Se han probado clientes de loopback y recorridos en pseudoterminal con secuencias de teclado y ratón.

Consulta [DEVELOPMENT.md](DEVELOPMENT.md) para entender los módulos, modificar contenido y ejecutar las pruebas.
