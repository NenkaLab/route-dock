# Primeros pasos

RouteDock ejecuta proxies, servidores VPN y túneles en paralelo. En el lienzo unes los bloques de **entrada**, por donde llega el tráfico, con los de **salida**, por donde sale. Un camino de una entrada a una salida es una **tarjeta**, y cada tarjeta se activa por separado.

## Crear una tarjeta

1. En **Inicio**, pulsa **Nueva tarjeta**.

2. Elige quién la usa: **Apps de este PC**, **Todo el PC** o **Teléfono y otros dispositivos**.

3. Elige por dónde sale: directo, un enlace compartido, una suscripción, un servidor proxy que conozcas o un bloque que ya esté en el lienzo.

4. Revisa el nombre y el puerto y pulsa **Crear y poner en marcha**. La tarjeta arranca y se prueba la conexión.

## Usar la tarjeta

- **Navegadores y apps**: clic derecho en el bloque de entrada → **Conectar clientes** → **Copiar dirección/enlace para clientes** y pégalo en los ajustes de proxy de la app.
- **Todo el PC**: clic derecho en un bloque HTTP o SOCKS5 + HTTP → **Conectar clientes** → **Usar como proxy del PC**. El ajuste anterior vuelve cuando la tarjeta se detiene o RouteDock se cierra.
- **Programas sin ajuste de proxy**: un **Reenvío de puertos** para una sola dirección, o un **TUN** para todos los programas.
- **Teléfonos y otros PC**: consulta el capítulo «Otros dispositivos».

## El interruptor general

El interruptor grande de **Inicio** afecta a todas las tarjetas. Apagado, las tarjetas en marcha rechazan conexiones nuevas y cortan las abiertas. Cada tarjeta conserva su propio estado.

## Bandeja

- Al cerrar la ventana, las tarjetas siguen en la bandeja. Para salir en su lugar, activa **Salir con el botón X** en Configuración → **Pantalla**.
- Un clic izquierdo en el icono abre el panel de estado: interruptor general, velocidad, interruptores IF y grupos.
- El menú del clic derecho tiene las tarjetas, **Detener todo** y **Salir**.

# Lienzo

## Añadir y unir bloques

- Pulsa **+** en la barra de herramientas, o haz clic derecho en un hueco, para añadir un bloque.
- Arrastra de un pin de salida al pin de entrada de otro bloque para unirlos.
- Haz doble clic en un bloque para editarlo. Ejecutar, copiar, medir y agrupar están en el menú del clic derecho.
- Mueve la vista con el botón central del ratón y usa la rueda para el zoom. **Ajustar** muestra todos los bloques.

## Líneas

- Arrastra una línea por su extremo para llevarla a otro pin. Si la sueltas en un hueco, se corta.
- Haz doble clic en una línea para añadir un punto de curva. Selecciónalo y pulsa Supr para quitarlo.
- **Forma de las líneas**, en el menú del lienzo, cambia entre curvas, ángulos rectos y rectas. El menú de una línea solo cambia esa.
- Con **Flujo de tráfico**, las líneas se engrosan según el tráfico que llevan.

## Ordenar

- **Agrupar bloques** mete los bloques seleccionados en un marco con nombre que se pliega en un solo bloque. Mantén Alt al arrastrar para meter o sacar un bloque.
- **Paso directo** reúne muchas líneas en una caja, y un **Par inalámbrico** une dos bloques lejanos sin línea.
- **Nota** pone texto en el lienzo, y **Minimapa** muestra el conjunto y sus zonas en una esquina; en un lienzo grande, solo los alrededores de la vista. El botón de su parte inferior derecha abre un **mapa** sobre todo el lienzo: use la rueda para ampliar, arrastre para moverse y haga clic en una zona o un lugar vacío para ir allí.
- Con **Ajustar a la cuadrícula**, los bloques, los puntos de las líneas y las notas se ajustan a ella al arrastrarlos.
- Arriba a la derecha se ve **dónde está el centro de la vista**: el chunk y luego el lugar dentro de él. Haga clic para ir a otras coordenadas. Un chunk son 16 × 16 celdas de la cuadrícula con un + fino en el centro, y un borde rayado marca el final del lienzo.
- **Zona**, en el menú del lienzo, da nombre a un área. Arrastre para pintar sus chunks (con Mayús, un rectángulo) y elija nombre y color. La zona del centro de la vista aparece junto a las coordenadas; con dos o más zonas, un botón de lista a la izquierda de la barra de herramientas (a la derecha en pantallas pequeñas) lleva a ellas. Haga clic derecho dentro de una zona para cambiarla o eliminarla.

## Reutilizar bloques

- Los **Fragmentos** guardan una copia de los bloques seleccionados. Cada copia insertada es independiente y hay que volver a escribir las contraseñas.
- Los **Prefabricados** siguen vinculados. Tras cambiar una copia, aplica los cambios a todas desde el menú **Prefabricado**. Lo que cambiaste a mano en las demás se conserva.
- Los **Perfiles** guardan todo el lienzo con un nombre, como Casa y Trabajo. Al cambiar, primero se guarda el lienzo actual.
- **Importar una configuración de Clash / sing-box** convierte sus servidores, grupos y reglas en bloques. Lo que no tiene un bloque equivalente aparece en el registro.
- Perfiles, fragmentos y prefabricados se pueden guardar en un archivo. El de un perfil siempre lleva contraseña. Sin contraseña, el de un fragmento o prefabricado omite contraseñas y claves, pero las direcciones de los servidores quedan legibles.

## Modo de inspección

**Comprobar una conexión** indica si un bloque llega a otro y, si no, por qué. **Probar reglas** dice qué regla se aplica a un sitio o dirección.

## Teclas

| Tecla | Acción |
|---|---|
| Ctrl+Z / Ctrl+Y | Deshacer / rehacer |
| Ctrl+F | Buscar un bloque |
| Ctrl+A | Seleccionar todo |
| Ctrl+D | Duplicar |
| Ctrl+G | Agrupar |
| F2 | Cambiar nombre |
| Intro | Editar |
| Supr | Eliminar |
| Flechas | Mover los bloques seleccionados |
| Ctrl+flechas | Ir al bloque contiguo |
| Ctrl+0 | Ajustar |

# Bloques

## Entrada

| Tipo | Notas |
|---|---|
| SOCKS5, HTTP, SOCKS5 + HTTP | Usuario y contraseña opcionales. HTTP y SOCKS5 + HTTP pueden ser el proxy del PC |
| SOCKS4 / 4a | Sin contraseña, úsalo solo en este PC |
| HTTPS | Un proxy HTTP sobre TLS |
| Servidor Shadowsocks, Hysteria2, VLESS, VMess, Trojan, TUIC, AnyTLS | Los clientes se conectan con un enlace compartido o un código QR |
| Servidor WireGuard, OpenVPN | Añade un dispositivo y dale su archivo `.conf` u `.ovpn` |
| Reenvío de puertos | Envía un puerto a una dirección fija, por TCP, UDP o ambos |
| Servidor DNS | Responde a este PC o a otros dispositivos |
| TUN | Recibe el tráfico de todos los programas, de los elegidos o de todos menos esos. Necesita permisos de administrador |

- **Dirección de escucha**: `127.0.0.1` solo acepta este PC, `0.0.0.0` acepta también otros dispositivos.
- **Detectar nombres de sitio** lee el nombre en la conexión, así que las reglas de dominio también valen para programas que se conectan por IP.
- **Puerto del archivo PAC** ofrece un archivo de proxy automático en `http://<dirección>:<puerto>/proxy.pac`.
- Cada tarjeta puede tener su programación, límite mensual, DNS y dominios permitidos.
- Las consultas DNS de los programas que una tarjeta TUN no recibe siguen pasando por la tarjeta. Una VPN con kill switch puede bloquear las conexiones nuevas hacia el TUN.

## Salida

| Tipo | Notas |
|---|---|
| Direct | Directo desde este PC. Se pueden elegir la tarjeta de red y el orden IPv4 / IPv6 |
| HTTP, HTTPS, SOCKS4, SOCKS5 | Un servidor proxy |
| Shadowsocks | Cifrados 2022 y AEAD, con obfs, v2ray-plugin o ShadowTLS |
| Hysteria2, Hysteria | QUIC. Hysteria2 admite Salamander y salto de puertos |
| VLESS, VMess, Trojan | TLS, WebSocket, gRPC, HTTPUpgrade, HTTP y QUIC. VLESS también tiene REALITY y Vision |
| AnyTLS, TUIC | Túneles TLS y QUIC |
| WireGuard | Lee un archivo `.conf` |
| SSH | Contraseña o clave privada. Solo TCP |
| Suscripción | Carga la lista de servidores de un proveedor y usa el más rápido o el que elijas |
| Grupo | Varias salidas como una sola |
| Block | Rechaza conexiones de la forma que elijas |

- **A través de** lleva la conexión de la salida por otra salida.
- **Interfaz de red** elige la tarjeta de red, un adaptador VPN o una línea directa.
- **Detectar desde el servidor** rellena el SNI y muestra la huella del certificado. Con un certificado autofirmado, desactiva la verificación y fija la huella.
- **Comprobar conexión** prueba los ajustes del editor antes de guardarlos.

## Enlaces compartidos y suscripciones

- Copia un enlace compartido y elige **Desde un enlace compartido (portapapeles)** en el menú del lienzo para convertirlo en un bloque. Lee enlaces `ss`, `vless`, `vmess`, `trojan`, `anytls`, `tuic`, `hysteria2`, `hysteria`, `socks` y `http`.
- Una suscripción lee listas de enlaces compartidos y YAML de Clash. Si la lista está vacía, cambia **Descargar como** a Clash o v2rayN.

# Enrutamiento

## Router

Las reglas se miran desde arriba y se aplica la primera que coincide. Lo que no coincide con ninguna va a **Predeterminado**.

1. Clic derecho en el lienzo → **Añadir router** → **Router**.

2. Une una tarjeta a su entrada y haz doble clic en el router.

3. Pulsa **Añadir regla** y elige una plantilla o una regla vacía. Añade condiciones con **Añadir condición**.

4. En **entonces →**, elige a dónde va el tráfico que coincide.

| Condición | Ejemplo |
|---|---|
| Dominio | `example.com`, con o sin subdominios |
| Palabra clave del dominio | `video` |
| IP / rango | `10.0.0.0/8` |
| País GeoIP | `kr, jp` |
| Categoría Geosite | `netflix, category-ads-all` |
| Puerto de destino | `443, 8000-9000` |
| Programa | `chrome.exe`. Solo en este PC |
| IP / rango del cliente | `192.168.0.10` |
| Desde tarjetas | Solo el tráfico de las tarjetas que indiques |
| Lista de reglas | Una lista de sing-box, Clash, AdGuard o hosts, por URL o archivo |

Dentro de una regla basta con una de las condiciones de destino (dominio, IP, país, categoría, lista). Puerto, programa, cliente y tarjeta deben coincidir además.

## IF

Un bloque IF tiene dos salidas, **entonces** y **si no**. Decide por una condición o por un interruptor que cambias a mano. Con la salida en **entonces** y Block en **si no**, sirve de kill switch. También se cambia desde Inicio, la bandeja, un atajo, una programación o una rutina.

## Grupo

- **El más rápido automáticamente**: mide los miembros y usa el más rápido.
- **Conmutación en orden**: pasa al siguiente miembro cuando el actual deja de responder.
- **Manual (elegir uno)**: usa el miembro que elijas, también desde la bandeja o un atajo.

## DNS

Un bloque DNS va justo detrás de una tarjeta y resuelve sus nombres: varios servidores (UDP, TCP, DoT, DoH, DoQ, HTTP/3), reglas por dominio y registros fijos. A cada servidor se le puede preguntar por su propia salida.

## Cadenas

Elige otra salida en **A través de** para conectarte por ella. Algunas combinaciones no funcionan:

- Hysteria e Hysteria2 no pueden pasar por otra salida.
- WireGuard y TUIC necesitan UDP, así que no pueden pasar por un proxy HTTP, HTTPS o SOCKS4.

# Otros dispositivos

## Aceptar otros dispositivos

1. Pon la dirección de escucha de la entrada en `0.0.0.0`.

2. Define un usuario y una contraseña. Sin ellos, cualquiera de la red puede usar la tarjeta.

3. Clic derecho en el bloque → **Conectar clientes** → **Código QR para clientes** o **Copiar dirección/enlace para clientes**, y añádelo en el dispositivo.

Si el bloque avisa de que el firewall de Windows bloquea otros dispositivos, elige **Permitir en el firewall de Windows** en su menú. Para conectarte desde fuera, elige **Abrir el puerto en el router** en el menú (el router necesita UPnP) o reenvía el puerto tú mismo. Una tarjeta sin autenticación y una tarjeta DNS no se pueden abrir. WireGuard, Hysteria2 y TUIC usan UDP.

## Suscripción

Activa **Suscripción para otros dispositivos** en Configuración → **Acceso remoto** y añade su dirección en la app del dispositivo. Las tarjetas de servidor en marcha llegan juntas. Para apps de Clash, añade `/clash` a la dirección. WireGuard y OpenVPN no se incluyen. La dirección lleva las contraseñas: no la compartas.

## Aplicación web

La aplicación web es la ventana de RouteDock en un navegador. Necesita el bloqueo de la aplicación y una cuenta web.

1. Activa el bloqueo en Configuración → **Bloqueo de la aplicación**.

2. En Configuración → **Acceso remoto**, añade una cuenta y elige qué puede hacer.

3. Activa **Aplicación web**. En este PC se abre en la dirección que se muestra.

4. Para abrirla desde un teléfono u otro PC, elige un certificado en **HTTPS** y activa **Otros dispositivos**.

- Con un certificado autofirmado, el navegador avisa en la primera visita. Con un dominio, Let's Encrypt obtiene un certificado de confianza y lo renueva. Si añades los registros DNS de forma manual, en su lugar te avisa para renovarlo.
- **Solo dispositivos registrados** hace esperar a un dispositivo nuevo hasta que lo apruebes.
- **Solo dispositivos conectados a una tarjeta** acepta únicamente dispositivos ya conectados a una tarjeta de este PC.
- En Windows, la fila **Firewall de Windows** muestra si otros dispositivos tienen permitido el acceso. Ahí lo permites o dejas de permitirlo.
- Para acceder desde Internet, elige **Abrir puerto** en la fila **Puerto del router** y usa la dirección mostrada. El router necesita UPnP y una dirección pública. El puerto se cierra al salir de RouteDock.
- **Certificado para otros dispositivos** muestra la página de inicio de sesión solo a los que tienen un archivo creado aquí.
- **Mi cuenta**, en el navegador, cambia la contraseña y añade un código en dos pasos o una llave de acceso. Las llaves de acceso necesitan un dominio y un certificado de confianza.
- Quienes tienen abierto el lienzo ven los punteros de los demás, lo que tienen seleccionado y los bloques, líneas y notas mientras se mueven. Haz clic en un círculo de arriba a la izquierda para ir a su puntero, o clic derecho para seguirlo. La ventana del PC también puede **Bloquear la edición**, en todos los dispositivos de esa cuenta, y **Cerrar su sesión**.
- **Chat**: con otras personas en el lienzo y ningún bloque seleccionado, pulse Intro o el botón de chat abajo a la derecha. Intro envía. Solo reciben un mensaje quienes tienen el lienzo abierto en ese momento; no se guarda, así que quienes lleguen después no lo ven.
- Las contraseñas y claves guardadas nunca se envían al navegador.

# Automatización

## Rutinas

Una rutina hace sus pasos en orden cuando algo la inicia. En la página **Rutinas**, pulsa **Añadir una rutina**.

| Parte | Qué se define |
|---|---|
| **Cuándo** | Qué la inicia: una hora, una red, una dirección que responde, una tarjeta, un interruptor, otra rutina. Sin nada, solo se inicia con **Ejecutar ahora** |
| **Solo si** | Condiciones que se comprueban justo antes de empezar |
| **Qué hace** | Pasos: cargar un perfil, encender o apagar una tarjeta, un interruptor o RouteDock, elegir un miembro de grupo, avisar, esperar o decidir con **Si** |
| **Cuando termina** | Dejar todo como está, deshacer lo que cambió o hacer otros pasos |

- **Esta red** rellena la red actual, y **Comprobar ahora** prueba una dirección al momento.
- **No** invierte una condición.
- Con una tarjeta TUN en marcha, elige un adaptador de red para comprobar direcciones. Si no, puede responder el propio TUN.

## Programación

Las tarjetas, los interruptores IF y los grupos manuales tienen una **Programación** en su editor. Sigue el reloj de este PC mientras RouteDock está abierto.

## Atajos

- Los **Atajos de teclado** de Configuración → **Sistema e inicio** funcionan en cualquier programa: encender o apagar RouteDock, cambiar un interruptor o pasar un grupo al siguiente miembro.
- En Windows, **Crear un acceso directo en el escritorio**, en el menú de una tarjeta, un interruptor o una rutina, pone esa acción en el escritorio. Si RouteDock está bloqueado, pide desbloquear solo para esa acción.

## Línea de comandos

`routedock-ctl` controla RouteDock desde una terminal o un script.

| Comando | Acción |
|---|---|
| `routedock-ctl status` | Mostrar tarjetas, interruptores y grupos |
| `routedock-ctl start <tarjeta>` | Iniciar una tarjeta. También `stop` y `restart`, y `all` para todas |
| `routedock-ctl switch <nombre> on` | Encender un interruptor IF. También `off` y `toggle` |
| `routedock-ctl group <nombre> <miembro>` | Elegir un miembro de grupo |
| `routedock-ctl profile <nombre>` | Cargar un perfil |
| `routedock-ctl routine <nombre> run` | Ejecutar una rutina |

La lista completa está en Configuración → **Acerca de** → **Línea de comandos**.

# Supervisión

## Estadísticas y conexiones

- **Estadísticas** muestra el tráfico total, por tarjeta o por salida, en directo o de la última hora, día o mes.
- **Conexiones** lista las conexiones abiertas con su programa, tarjeta, regla y salida. Se pueden cerrar una a una o todas a la vez.

## Prueba de red

- **Prueba de conexión** abre sitios conocidos a través de una tarjeta y muestra cuánto tarda cada paso. Puedes añadir tus sitios.
- **Prueba de velocidad** mide la bajada, la subida y la latencia de una tarjeta o una salida. **Ping bajo carga** muestra cuánto crece el retardo con la línea llena.

## Comprobar una salida

En el menú del clic derecho de un bloque de salida:

- **Medir la latencia** y **Probar velocidad (bajada y subida)** muestran el resultado en el bloque.
- **Comprobar IP y DNS de la salida** muestra la dirección que ven los sitios y los servidores DNS en uso, y avisa si están en países distintos.
- **Vigilar salidas**, en Configuración → **Tarjetas y DNS**, te avisa cuando una salida deja de responder.

## Registro

- Filtra por tarjeta y tipo, o busca con Ctrl+F.
- Clic derecho en una conexión → **Mostrar su ruta en el lienzo** para ver los bloques por los que pasó.
- En Configuración → **Registros y copia de seguridad**, los registros se pueden guardar en archivos, con las direcciones ocultas si quieres. Los avisos y errores se conservan siempre 7 días.

# Configuración y copias

Los cambios se aplican con **Aplicar** o Ctrl+S. Ctrl+F busca en todos los ajustes.

## Inicio y actualizaciones

- **Iniciar al iniciar sesión** arranca RouteDock en la bandeja.
- **Ejecutar como administrador** (Windows) evita la pregunta cada vez que arranca una tarjeta TUN.
- **Bloquear acceso externo** (Windows) añade una regla de firewall que impide a otros dispositivos llegar a cualquier tarjeta.
- **Buscar actualizaciones automáticamente** comprueba una vez al día. Las versiones instaladas se actualizan desde la aplicación.

## Copia de seguridad

- **Hacer una copia de los ajustes** guarda bloques, ajustes, perfiles, fragmentos y prefabricados en un archivo `.rdconf` cifrado. Sin su contraseña no se puede abrir.
- Al restaurar, **Reemplazar** lo sobrescribe todo y **Añadir** pone los bloques junto a los tuyos. Los perfiles, fragmentos y prefabricados reemplazados no vuelven con Deshacer.
- Los archivos de **Guardar la configuración automáticamente** solo se abren con esta cuenta de usuario. **Restaurable en otros PC** quita ese límite, pero el archivo contiene entonces las contraseñas sin cifrar.
- Abre solo archivos de personas de confianza. Tu tráfico va a donde diga el archivo.

## Carpeta de configuración

| Sistema | Carpeta |
|---|---|
| Windows | `%APPDATA%\RouteDock` |
| macOS | `~/Library/Application Support/RouteDock` |
| Linux | `~/.config/RouteDock` |

Para usar otra carpeta, define la variable de entorno `ROUTEDOCK_HOME`. Las contraseñas y claves se guardan cifradas.

# Bloqueo de la aplicación

El bloqueo cifra toda la configuración y pide desbloquear al abrir la ventana y antes de cambiar ajustes. Las tarjetas siguen en marcha mientras está bloqueada.

## Activarlo

1. Añade una forma de desbloqueo en Configuración → **Bloqueo de la aplicación**.

2. Apunta la **Frase de recuperación**. Abre la configuración cuando se pierden las demás formas. Sin ella, no se puede recuperar.

3. Elige cuándo bloquear: tras un tiempo sin actividad o junto con el equipo.

## Formas de desbloqueo

| Forma | Funciona en |
|---|---|
| Contraseña | Cualquier PC |
| PIN | Este PC y esta cuenta de usuario |
| Archivo de clave | Cualquier PC. Guárdalo en una memoria USB |
| Windows Hello, Touch ID, huella digital | Este PC y esta cuenta de usuario |
| Llave de seguridad (FIDO2), YubiKey | Cualquier PC con Windows |
| Llave de acceso del teléfono | Este PC y esta cuenta de usuario |
| Red de confianza, servidor de claves de la empresa, esta cuenta del sistema | Inicia las tarjetas sin preguntar. La ventana sigue preguntando |

Basta con una para abrir, así que añade al menos dos.

## Más protección

- **Código en dos pasos** pide además el código de una app de autenticación.
- **Bloqueo de administrador** deja cambiar los ajustes solo con las formas del administrador. Las demás solo abren RouteDock.
- **Pausar el bloqueo** detiene el bloqueo automático durante un tiempo.
- **Borrar tras intentos fallidos** elimina la configuración tras el número de intentos fallidos que fijes.

# Línea directa

Una línea directa envía los bloques elegidos directamente por una tarjeta de red, aunque una VPN o un TUN controle la red de todo el PC.

Ese tráfico muestra tu dirección IP real y no lo protege la VPN. En una red de empresa o escuela puede incumplir las normas, y el uso es responsabilidad tuya.

## Configurarla

1. En Configuración → **Línea directa**, añade una VM y elige su tarjeta de red.

2. Lee el aviso, marca la casilla y créala. La primera vez se descarga la imagen de la VM.

3. En el editor de un bloque de salida, elige la línea directa en **Interfaz de red**.

## Qué necesita

| Sistema | Necesita |
|---|---|
| Windows, **Rápido (Hyper-V)** | Pro, Enterprise o Education, y permisos de administrador |
| Windows, **Compatible (QEMU)** | Cualquier edición. Una descarga adicional en los ajustes y [Npcap](https://npcap.com), que instalas tú |
| Linux | `ip` (iproute2) y `pkexec`. Usa un espacio de nombres de red en vez de una VM |
| macOS | Apple Silicon |

Con Hyper-V, la VM aparece en el router como otro dispositivo. Si tu proveedor solo da una dirección por línea, puede que no reciba ninguna.

## Si no conecta

- **Comprobar ahora** prueba la VM al momento y muestra su estado.
- **Recuperar automáticamente** pide otra vez la dirección y luego reinicia la VM.
- Si Hyper-V sigue fallando, elige **Compatible (QEMU)** en **Cómo se ejecutan las VM**.

# Solución de problemas

| Problema | Qué hacer |
|---|---|
| Una tarjeta no arranca | Lee el motivo en la tarjeta. Si el puerto está ocupado, cámbialo o cierra el otro programa |
| Conecta, pero no abre ningún sitio | Comprueba el interruptor general de Inicio, las reglas del router y los dominios permitidos. **Probar reglas** muestra cuál se aplica |
| Otros dispositivos no se conectan | Pon la dirección de escucha en `0.0.0.0`, permítela en el firewall y, desde fuera, reenvía el puerto |
| Error de certificado o de nombre del servidor | Pulsa **Detectar desde el servidor** en el editor de la salida |
| Una suscripción está vacía | Cambia **Descargar como** a Clash o v2rayN |
| TUN no arranca | Acepta el aviso de administrador. Si sigue fallando, cambia la pila |
| IPv6 deja de funcionar con TUN | Desactiva **Ruta estricta** |
| Una salida va lenta o inestable | Compárala con otras usando **Medir la latencia** y **Prueba de velocidad** |
| Has olvidado la contraseña del bloqueo | Usa otra forma de desbloqueo o la frase de recuperación |

## Ayuda

- Errores e ideas: [abrir una incidencia](https://github.com/NenkaLab/route-dock/issues)
- Problemas de seguridad: [informar en privado](https://github.com/NenkaLab/route-dock/security/advisories/new)
- Problemas de accesibilidad: [cuéntanoslo](https://github.com/NenkaLab/route-dock/issues/new?template=accessibility.yml)
