# Desarrollo de Lumbre

## Punto de entrada

El paquete `ai_game` tiene una biblioteca y un binario. Ambos se compilan en el mismo workspace de Cargo. La biblioteca exporta los tipos compartidos, el catálogo, el protocolo, la simulación y las primitivas gráficas. El binario contiene los argumentos, el cliente y la interfaz. Esta división permite probar `Game` y `Server` sin abrir una terminal ni duplicar reglas.

Para seguir una acción concreta empieza por [Play::key](src/client/play.rs), abre [Action](src/protocol.rs), localiza su rama en [Game::act](src/server/actions.rs) y mira cómo [View::update](src/server/view.rs) publica el resultado. Para cambiar el contenido empieza por [assets](assets/).

| Ruta | Responsabilidad |
|---|---|
| `src/main.rs` | Señales, argumentos, semilla aleatoria, ruta del mundo, arranque |
| `src/shared.rs` | Coordenadas, zonas, capas de terreno y validación de nombres y texto |
| `src/protocol.rs` | Contrato de mensajes, límites y transporte TCP `Wire` |
| `src/content/mod.rs` | Tipos del catálogo y carga y validación de JSON |
| `src/content/inventory.rs` | Pilas, huecos, traslados, consumo y fabricación |
| `src/world/mod.rs`, `config.rs` | Parámetros, cachés, mezcla de semilla y coordenadas |
| `src/world/surface.rs`, `cave.rs` | Generación de la superficie y de cada cueva |
| `src/world/light.rs` | Visibilidad, fuentes de luz, atenuación, color del cielo |
| `src/server/mod.rs` | Estado vivo, sesiones, colisiones y supervivencia |
| `src/server/time.rs` | Reloj solar, uso de camas y coordinación del descanso |
| `src/server/actions.rs` | Movimiento, uso, construcción, minería, inventarios y producción |
| `src/server/creatures.rs`, `combat.rs` | Aparición, decisiones, rutas, ataques, daño, muerte y proyectiles |
| `src/server/network.rs`, `view.rs` | Bucle fijo, clientes, descubrimiento y deltas por observador |
| `src/server/save.rs` | Esquema de partida, validaciones y escritura atómica |
| `src/client/mod.rs`, `menu.rs` | Ajustes, bucle de presentación, menús de inicio y formularios |
| `src/client/link.rs`, `play.rs` | Servidor en hilo local, búsqueda LAN, eventos y réplica del jugador |
| `src/client/scene.rs`, `panels.rs` | Capas visibles, HUD, inventario, mapa, chat, pausa y muerte |
| `src/graphics/` | `frame.rs` para píxeles y etiquetas, `sprites.rs` para el atlas, `camera.rs` para las transformaciones y `terminal.rs` para ANSI |
| `tests/` | Escenarios de integración de supervivencia y red |

## Ejecución y autoridad

`main` registra SIGINT, SIGTERM y SIGHUP en una bandera atómica. Con `--server` crea un servidor independiente. Sin argumentos carga los ajustes, entra en la pantalla alternativa y abre el menú. Crear o cargar construye `Options`, obtiene el bloqueo del mundo y abre el servidor. El modo individual usa `127.0.0.1:0`, que deja al sistema elegir un puerto. Alojar escucha en todas las interfaces IPv4. En ambos casos `Link::start` conserva el hilo del servidor y conecta el cliente por loopback. `Link::join` permite conectarse directamente a otro equipo.

`--demo` entra directamente en `Play` con los ajustes integrados y `Link::demo`. Usa el mismo servidor individual en loopback con una semilla nueva y `Options::path = None`. Sin ruta, el servidor omite la creación del directorio y del bloqueo, la carga, el guardado inicial, los autoguardados y el guardado final. Al salir de la partida el cliente cierra el hilo y termina el proceso.

### Servidor

Un solo hilo escribe `Game`. El servidor usa sockets no bloqueantes y un plazo periódico calculado con `Instant`. Cada paso de `Server::run_loop` hace lo siguiente.

1. Atiende consultas UDP y acepta conexiones TCP pendientes.
2. Lee un máximo de ocho mensajes por conexión. Antes de aceptar acciones exige un saludo válido. Cada acción se valida contra el estado resultante de las anteriores. Dos jugadores que toman una misma pila se procesan secuencialmente.
3. Ejecuta `Game::tick` salvo pausa individual. Avanza hambre, regeneración y trabajos de minería. Una vez por segundo revisa cachés, hornos y cultivos. Actualiza criaturas y proyectiles.
4. Distribuye el chat y calcula una vista por conexión. Guarda al vencer el intervalo de autoguardado y duerme hasta el paso siguiente. Si se retrasa evita acumular una ráfaga de pasos.
5. Al recibir la señal de salida guarda el mundo. Si falla el bucle también intenta guardarlo antes de devolver el error.

El periodo normal es 50 ms. Todas las duraciones de juego se convierten en ticks. En modo dedicado el reloj y los procesos de producción avanzan aunque no haya jugadores conectados. Los personajes desconectados no reciben ataques ni pierden comida.

### Cliente

`client::run` consulta las dimensiones, reutiliza el framebuffer, recoge eventos pendientes y limita los FPS con un descanso. `Play::frame` consume mensajes, ajusta el rectángulo solicitado, actualiza la cámara y procesa el teclado y el ratón. Después dibuja el mundo, las entidades, el HUD y el panel activo. `Terminal::draw` envía las diferencias.

En Kitty se solicitan eventos de pulsación, repetición y liberación y los símbolos alternativos del teclado. Con el zoom asignado a `+`, también se acepta `=` si está libre. `Play::held` combina direcciones. En otras terminales se admiten pasos individuales, repetición y teclas diagonales. Los atajos del mundo proceden de `settings.json`. La navegación de los paneles se define en `panels.rs`.

**Ejemplo de extremo a extremo.** Al pulsar V con una antorcha seleccionada, el cliente calcula la casilla apuntada y envía `Request::Act(Action::Place(pos))`. La sesión identifica al jugador. El servidor obtiene por sí mismo la zona, la posición, el índice equipado y la pila. `place` comprueba distancia, oclusión, capa, ocupación y material. Consume una unidad e inserta el bloque en `Save::changes`. La revisión invalida las vistas. Cada `View` calcula la iluminación y decide qué información puede ver su jugador. Los clientes aplican el cambio recibido y dibujan la casilla en la nueva luz.

## Espacio, generación y persistencia

`Pos` contiene dos `i32`. X crece a la derecha, Y hacia abajo. `Location` combina una posición con `Zone::Surface` o `Zone::Cave(entrada)`. La entrada se identifica por sus coordenadas en superficie. Dos cuevas pueden tener la misma coordenada interior sin compartir objetos. Las distancias de interacción son euclídeas y se comprueba la zona antes de actuar.

Las capas de `Tile` son `ground`, `floor` y `object`. Los objetos caídos se indexan por separado en `Save::drops`. Jugadores, criaturas y proyectiles tienen su propia ubicación. Una antorcha sobre tablones ocupa `object`. Al desmontarla los tablones siguen en `floor`. La siguiente extracción retira ese suelo y reaparece el terreno base. El agua bloquea el paso si carece de suelo.

### Superficie

`World::tile` calcula la clave del chunk con `div_euclid` y el índice interno con `rem_euclid`. Para tamaño 16, X = −1 pertenece al chunk −1, columna 15. Los chunks se materializan al consultarlos. Una vez por segundo `World::retain` conserva los que están a distancia configurada de algún jugador de superficie y las cuevas que siguen ocupadas. Los parámetros por defecto son 16 casillas por lado y distancia de retención 3 en cada eje.

El generador mezcla semilla, coordenadas mundiales y una constante distinta para cada campo. Interpola ruido de valor a dos escalas para altura, humedad y ríos. Las zonas de altura baja forman lagos y una banda alrededor de una isolínea forma los ríos. Cada bioma tiene un centro de altura y humedad. Se elige el más cercano con una pequeña perturbación en los bordes. Los recursos usan un muestreo independiente y las claves de un `BTreeMap` dan orden estable a las probabilidades.

Hay una excepción intencionada junto a `(0,0)`. `surface::generate_tile` prepara materiales iniciales y un paso despejado hasta `(12,0)`. El resto de entradas se distribuye con `entrance_probability`. Cambiar el tamaño de chunk conserva las muestras del ruido porque se evalúan en coordenadas mundiales.

### Cavernas

`Cave::generate` deriva la semilla de la entrada, sortea paredes, conserva un borde de roca madre y ejecuta el autómata en dos buffers. Por defecto son 63 × 63 celdas, 46 % de paredes iniciales y cinco iteraciones. Una celda queda abierta si hay al menos cinco abiertas en la ventana 3 × 3, incluyéndose a sí misma. El generador despeja la sala central, identifica regiones por cuatro vecinos, rellena islas pequeñas y abre corredores hasta las restantes.

La salida se coloca en el centro. Las vetas se sortean en paredes contiguas a espacio transitable. Si está habilitado el cristal y el sorteo falla, se garantiza una veta. Los enemigos se incorporan durante la simulación según el terreno `cave` y la luz. El exterior devuelve roca madre. No hay un subsuelo continuo ni cofres de botín generados.

### Guardados

La caché de `World` contiene el terreno original. `Game::tile` busca primero en `Save::changes` y `edit` copia la casilla generada en la primera modificación. Utiliza `edit` al cambiar geometría para invalidar la iluminación. El guardado omite los chunks generados intactos.

El JSON de formato 1 contiene `format`, `seed`, `tick`, `skipped_ticks`, `generation`, `rules`, `players`, `changes`, `drops` y `mobs`. Los mapas de coordenadas se serializan como listas de pares mediante `save::spatial`. Cada `Change` guarda la casilla completa y opcionalmente inventario del cofre, tick de maduración o par de fin de fundición y producto. El campo opcional `known_as` registra el último aspecto de la construcción que conoce cada jugador. Se inicia vacío en partidas antiguas y se borra al desmontar el bloque. El jugador conserva su zona, posición, aparición, última muerte, equipo, selección, vida, comida y mapa explorado.

La sesión, las conexiones, el chat, los proyectiles y una extracción sin terminar son transitorios. Los encuentros a más de 40 casillas de todos los jugadores activos pueden desaparecer en el siguiente ciclo de aparición. Los objetos que soltaron permanecen.

En mundos persistentes, `Server::bind` mantiene un bloqueo de archivo separado durante la sesión. `Save::store` escribe un temporal en el mismo directorio, vacía el buffer, sincroniza el archivo, lo renombra y sincroniza el directorio. Se rechazan versiones incompatibles y referencias desconocidas al catálogo. Antes de retirar IDs o cambiar el esquema conserva copias y añade una migración explícita. Los mundos guardan parámetros, pero usan los algoritmos y el catálogo del ejecutable actual.

## Simulación

**Reloj y camas.** `Game::clock` y `Game::phase` comparten la misma hora solar. Suman a `Save::tick` el desplazamiento inicial del 34 % del día y `Save::skipped_ticks`, que por defecto vale cero en partidas antiguas. Los plazos de la simulación siguen usando solo `tick`. Entre las 18:00 y las 06:00, `use_bed` marca la sesión como dormida tras validar distancia y visión. `check_sleep` revisa que siga disponible la cama y que todos los jugadores vivos conectados en superficie duerman. Entonces añade a `skipped_ticks` el tiempo que falta hasta las próximas 08:00 y los despierta. Tras medianoche conserva el número de día. La espera es transitoria y los mensajes llegan mediante `Reply::Notice`. Los cambios de hora se sincronizan con el estado habitual.

- **Movimiento.** `walk` admite componentes entre −1 y 1 y rechaza el vector nulo. `can_step` comprueba destino y ambos vecinos ortogonales de una diagonal. El siguiente paso se habilita tras `ceil(hz × distancia / velocidad)` ticks. El redondeo introduce una pequeña diferencia en favor del movimiento axial.
- **Extracción.** `start_work` resuelve la capa superior y compara familia y nivel de la herramienta. El tiempo es `seconds / (1 + 0,8 × nivel efectivo)`. Cero segundos marca una estructura permanente. `finish_work` vuelve a comprobar alcance, herramienta y casilla. Los materiales se recogen automáticamente si caben. Un horno activo queda protegido hasta entregar su producto.
- **Inventario.** `Stack` guarda ID, cantidad y usos restantes. Los índices 0–26 son la mochila, 27 y 28 el casco y la coraza, y 29–55 el cofre abierto. `transfer` verifica ambos destinos incluso en intercambios. Cantidad cero intenta mover toda la pila y deja el sobrante si se alcanza el máximo. Una cantidad explícita exige espacio suficiente.
- **Recetas.** `stations` encuentra estaciones próximas con línea de visión. `craft` prueba el consumo y el resultado en una copia de la mochila. Solo se confirma la operación completa. Para el horno, `consume` valida ingredientes y combustible y entrega un producto que se difiere en `Change::furnace`. El servidor también decide si una cosecha está madura.
- **IA.** Las especies proceden de `mobs.json`. El sorteo ponderado filtra por suelo y oscuridad. Se reserva espacio para hostiles. Cada criatura tiene plazos de movimiento y ataque. Los animales deambulan y huyen tras recibir daño. Los hostiles patrullan, detectan por distancia y buscan una vía al jugador. Prueban el paso directo con visión y recurren a una búsqueda en anchura limitada a unas 180 posiciones si hace falta. Se decide al vencer el plazo de movimiento.
- **Combate.** `hit` comprueba distancia, visibilidad y enfriamiento. El arco consume una flecha y `fly` visita las casillas de la trayectoria comprobando colisiones en tiempo de vuelo. Los arqueros hostiles también generan proyectiles. `damage` aplica reducción porcentual por armadura hasta el 85 %. El daño por hambre ignora la defensa. Al morir se vacían todos los huecos al suelo y `Respawn` busca una casilla libre cerca de la aparición.

## Píxeles, iluminación y visibilidad

`Frame` almacena RGB en orden de filas y etiquetas independientes. Para W columnas y H filas hay W × 2H píxeles. `Frame::pixel` y `rect` recortan escrituras. `text` trabaja en celdas. La cámara mantiene un centro lógico dentro del margen permitido respecto del jugador. `Camera::screen` devuelve la esquina de un sprite y `world` aplica la inversa con división euclídea. El cliente excluye las seis filas del HUD y el minimapa antes de convertir el ratón con `world(columna, fila * 2)`.

El atlas se analiza una vez. Los tamaños 2 y 4 usan versiones reducidas por promedio, con alfa según cobertura. Los demás toman muestras del original. El backend compara el resultado compuesto con la pantalla anterior, mueve el cursor a las diferencias y usa `▀` con foreground RGB para el píxel superior y background para el inferior. Agrupa la salida en una actualización sincronizada. El guardián de terminal restaura teclado, ratón, cursor, colores, ajuste de línea, pantalla y modo de entrada al salir del ámbito.

La luz y la información visible son decisiones distintas.

1. El servidor interpola el cielo de superficie a partir de la fracción del día. La fase inicial es 0,34. La cueva usa ambiente fijo `[35,38,53]`. `Game::sources` recoge luz personal y luces de construcciones próximas, incluidas las situadas fuera de la vista que alcanzan su interior.
2. `lighting` suma por canal con saturación. Para distancia normalizada `t` en 0–1, el factor es `1 − t²(3 − 2t)`. `visible` traza rayos de centro a centro recorriendo las líneas de la cuadrícula. La primera pared recibe luz y detiene el rayo. Una esquina con dos opacos también lo corta.
3. `View::terrain` exige luz suficiente y línea de visión desde el jugador o una antorcha. Los bloques con `grants_vision: true` en `assets/blocks.json` marcan las casillas alcanzadas por sus rayos en `LitCell::in_sight`, incluso a pleno sol. La propiedad pertenece a `Block`, fuera de los parámetros de luz personal que se guardan en la partida. Ante un fallo oculta recursos, inventariables e interacciones. Las vetas de cueva se representan como roca común y las puertas cerradas desconocidas como pared. Los bloques con `structure: true` conservan para cada jugador el último aspecto que vio al colocarlos, usarlos u observarlos directamente. Este recuerdo no da acceso a estaciones ni permite conocer cambios de estado de puertas ocultas. La geometría básica permanece. En superficie, los bloques con `scenery: true` (árboles, rocas y cactus) se distinguen sobre otros elementos del paisaje mientras reciban suficiente luz. Siguen ocultos tras muros. Esta excepción solo afecta al dibujo del bloque. Las entidades, vetas y objetos caídos necesitan visión desde el personaje o una antorcha. El servidor filtra criaturas, jugadores, objetos y proyectiles antes de serializarlos. Solo el terreno visible se añade al mapa personal.
4. `Scene` permite reutilizar el cálculo si no cambian zona, posición, jugadores cercanos, revisión o ambiente. El cliente compone las capas y `Frame::shade` interpola muestras vecinas por píxel. Evita mezclar a través de paredes. El resultado visual nunca concede permiso de interacción.

## Red

El transporte de juego es TCP. Cada trama lleva cuatro bytes de longitud sin signo en big endian seguidos exactamente de esa cantidad de bytes de JSON UTF-8. Serde usa etiquetas externas para los enums. Una orden de movimiento se representa como `{"Act":{"Move":[1,0]}}`. El límite es 2048 bytes por petición y 2 MiB por respuesta. `Wire` retiene lecturas y escrituras parciales y limita la cola de salida a 6 MiB.

- El primer mensaje es `Request::Hello { version, name, password }`. Hay diez segundos para identificarse. El servidor responde con `Welcome(1)` o `Error` y cierra en caso de fallo. Una conexión autenticada por la clave común solo puede emitir `Act`.
- `Action::View` solicita semiejes en casillas. Se limitan a 64 en X y 48 en Y y al valor de `vision`. El primer `State` incluye las casillas del rectángulo, inventario, estado y actores visibles. Los siguientes transmiten las casillas que cambian. `bounds` permite descartar las que salen del área. Al cambiar de zona se limpia la réplica. Los inventarios y la lista de actores se sustituyen completos cuando cambian. `close_chest` distingue cerrar de mantener el estado anterior.
- `Map` consulta solo terreno explorado en la zona actual y en un cuadrado de radio 60 alrededor de un centro desplazable. Se agrupan consultas a un máximo de diez por segundo. El chat acepta hasta 240 bytes sin caracteres de control y separa envíos por medio segundo. `Notice` lleva avisos recuperables.
- El descubrimiento del cliente IPv4 envía `LUMBRE/1` cada tres segundos al puerto UDP 42618 de broadcast y de loopback. El servidor responde al origen con una tupla JSON como `["Valle",42617,true]`. El último campo indica si hay clave. Si el puerto de anuncios está ocupado queda disponible la conexión TCP manual.
- La desconexión elimina la sesión y conserva el personaje. La siguiente conexión entrega otra vista inicial. La identidad se basa en el nombre. La clave viaja en claro y el descubrimiento carece de autenticación. Para Internet habría que proteger el transporte, negociar versiones y capacidades, incorporar identidades verificables, controlar el abuso y revisar el manejo de datos de pares no confiables.

## Configuración y ejemplos de ampliación

Los JSON y el atlas de `assets/` se incluyen con `include_str!`. Recompila tras cambiarlos y mantén el mismo catálogo en servidor y clientes. `settings.json` es la copia local editable de `assets/settings.json`. `world.json` y `rules.json` dan los valores iniciales para mundos nuevos. Las duraciones de reglas están en segundos, las distancias en casillas y la velocidad en casillas por segundo. Verifica los rangos en `Rules::validate` y `WorldConfig::validate`.

Los ejemplos siguientes son ampliaciones opcionales. En archivos indexados incorpora los miembros al objeto raíz. En `recipes.json` añade elementos a la lista. Usa IDs estables y un sprite con el mismo ID para cada elemento visible.

### Objeto y sprite

En `items.json` añade una fruta y en `blocks.json` agrega `["plum", 2]` a los `drops` de la zarza para poder conseguirla.

```json
{"plum":{"name":"Ciruela","food":12,"stack":16}}
```

En `sprites.txt` añade una cabecera y ocho filas ASCII de ocho símbolos. El punto es transparente. La paleta global se define con `palette clave=RRGGBB` y la cabecera permite sustituir colores locales. Se ignoran líneas vacías y líneas que empiezan por punto y coma.

```text
plum u=bd64ad q=703976
.....G..
....GM..
...MM...
..XuuX..
.XWuuqX.
.XuuqqX.
..XqqX..
...XX...
```

### Bloque y fuente de luz

Añade a `blocks.json` una lámpara. Su comportamiento se obtiene de las propiedades del bloque.

```json
{"lamp":{"name":"Lámpara fría","seconds":0.5,"drops":[["lamp",1]],"light":{"radius":6.0,"intensity":1.1,"color":[98,188,255]}}}
```

Añade `"lamp":{"name":"Lámpara fría","place":"lamp"}` a los objetos y `lamp @torch F=cceeff Y=5cc9ff O=3199ff` al final del atlas. La sintaxis `@torch` reutiliza un patrón definido antes. Una receta posible es `{"out":["lamp",1],"cost":[["torch",1],["crystal",1]]}`. Para un muro usa `solid: true` y `opaque: true` en su definición JSON. Para una valla basta con `solid`. Indica un tiempo positivo si quieres permitir el desmontaje.

### Herramienta, arma y receta

Se pueden añadir dos miembros en `items.json` sin modificar el combate ni la minería.

```json
{
  "alloy_pick":{"name":"Pico templado","stack":1,"durability":170,"tool":"pick","tier":3,"damage":5},
  "alloy_sword":{"name":"Sable templado","stack":1,"durability":130,"tool":"sword","tier":3,"damage":15,"range":1,"cooldown":0.42}
}
```

Reutiliza la forma de las herramientas de hierro en el atlas.

```text
alloy_pick @iron_pick l=fffccc i=f0bb63 o=915547
alloy_sword @iron_sword l=fffccc i=f0bb63 o=915547
```

Añade estas dos recetas al array existente. Omitir `station` permite fabricación manual. El índice de la receta viaja por red, así que los clientes deben compartir el orden de la lista.

```json
[
  {"out":["alloy_pick",1],"cost":[["iron",3],["wood",1]],"station":"bench"},
  {"out":["alloy_sword",1],"cost":[["iron",2],["coal",1]],"station":"bench"}
]
```

### Enemigo y bioma

Añade el miembro siguiente en `mobs.json` y crea el sprite `mire @slime` después del original. `chance` es un peso relativo entre especies elegibles. `night` exige oscuridad. Un hostil con alcance mayor que uno usa proyectiles.

```json
{"mire":{"name":"Limo de turba","hostile":true,"grounds":["forest","bog"],"night":true,"chance":1.5,"hp":18,"damage":6,"range":1,"speed":1.8,"drops":[["seed",2]]}}
```

Para el pantano agrega un elemento a `biomes` de `world.json`. Los valores de `objects` son probabilidades absolutas y su suma debe ser como máximo uno.

```json
{"ground":"bog","height":0.32,"moisture":0.89,"objects":{"tree":0.08,"bush":0.06,"grass_tuft":0.18}}
```

Añade `bog @forest g=426453 u=688154 z=34504a` al atlas y una rama `"bog" => [66,100,83],` en `client::scene::landscape` para el mapa. Prueba en un mundo nuevo. Los terrenos que no sean agua usan las reglas normales de paso.

### Objeto funcional

Un ahumadero que desbloquea una receta inmediata se puede construir con las reglas de estaciones existentes. En `blocks.json` añade `"smoker":{"name":"Ahumadero","solid":true,"seconds":1.3,"drops":[["smoker",1]]}`. En `items.json` añade `"smoker":{"name":"Ahumadero","place":"smoker"}` y en el atlas `smoker @furnace`. Agrega recetas para construirlo con madera y piedra y para cocinar carne con `"station":"smoker"`. `stations` reconoce IDs utilizados por recetas.

La interacción con F busca la estación en las recetas, así que este ejemplo funciona sin añadir una rama de Rust. Si necesitas producción diferida, define el trabajo en `Change`, consúmelo en `craft` y procesa su vencimiento en `production`. Comprueba qué debe ocurrir al desmontar el bloque, al vaciar el inventario o al recargar la partida a mitad del proceso.

### Una mecánica nueva

Para introducir daño por pisar una hoguera, localiza en `Game::tick` la iteración de jugadores vivos. Una vez por segundo, antes de `finish_work`, consulta `let loc = self.player(n).loc` y aplica `self.damage(n, 3, false)` si `self.tile(loc).object.as_deref() == Some("fire")`. Mueve después el daño y el intervalo a `Rules` si deben poder ajustarse. Reutiliza el daño existente para conservar armadura, muerte y objetos caídos. Añade pruebas con y sin armadura, al salir del fuego y al morir. Al ampliar reglas persistidas decide si los guardados anteriores reciben un valor por defecto o se migran.

### Un mensaje nuevo

Para medir latencia añade `Ping(u64)` a `Action` y `Pong(u64)` a `Reply`. Atiende el primero en `Peer::receive` junto a `Chat` con una respuesta por el mismo `Wire`. En el cliente guarda el instante local asociado al identificador, procesa `Pong` en `Play::frame` y descarta identificadores sin petición. Limita la frecuencia, actualiza `VERSION` si el cambio rompe compatibilidad y añade un viaje de ida y vuelta a `tests/network.rs`. El tiempo del cliente nunca interviene en los plazos del combate.

## Dependencias y comprobaciones

- `serde` genera las conversiones de los tipos compartidos y evita mantener codificadores duplicados.
- `serde_json` permite inspeccionar y editar datos, guardados y tramas con el mismo formato.
- `crossterm`, con la característica `events`, gestiona modo raw, ratón, eventos del teclado y secuencias de terminal. El renderizado diferencial y los sprites son propios.
- `signal-hook` permite solicitar un cierre limpio mediante una bandera en lugar de guardar desde un manejador de señal.

No se necesita un motor gráfico ni un ejecutor asíncrono. La red, los hilos, los plazos, los bloqueos y la escritura de archivos usan la biblioteca estándar.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --workspace
```

Las pruebas de red necesitan permiso para abrir sockets en loopback y disponer del puerto UDP 42618. `cargo test --lib` permite trabajar sin red. `cargo test --test survival` ejercita acciones y persistencia. `cargo test --test network` cubre sesiones simultáneas, identificación, descubrimiento, deltas, pausa y rechazo de entradas incorrectas.

**Límites y siguientes comprobaciones.** En mundos grandes el mapa explorado, las modificaciones y los objetos soltados permanecen en RAM. La revisión de cambios es global y las fuentes construidas se buscan entre las modificaciones. Conviene medir el coste antes de pasar a un índice espacial de luces o persistencia por regiones. El camino de las criaturas tiene presupuesto limitado y puede fallar en laberintos largos. Las transiciones del cielo cambian muchos colores y elevan el tráfico con zoom lejano. No hay migraciones automáticas. Quedan por validar el comportamiento prolongado bajo carga, la legibilidad con distintas fuentes de Kitty y los anuncios UDP entre equipos físicos.
