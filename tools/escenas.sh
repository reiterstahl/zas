# Escenas de probar-wine.sh; corren dentro del contenedor.

foto() { sleep "${2:-0.8}"; import -window root "/salida/$1.png"; }
tecla() { xdotool key --clearmodifiers "$@"; }
titulo() { xdotool search --name 'Zas$' getwindowname 2>/dev/null | head -1; }
espera_titulo() {
  for _ in $(seq 60); do [ "$(titulo)" = "$1" ] && return; sleep 0.1; done
  echo "FALLA: se esperaba el título «$1» y hay «$(titulo)»"
}
# Color de un punto de la pantalla, como RRGGBB.
color() { import -window root -crop "1x1+$1+$2" -depth 8 rgb:- | od -An -tx1 | tr -d ' \n'; }
espera_color() {
  local c
  for _ in $(seq 40); do c=$(color "$2" "$3"); [ "$c" = "$4" ] && return; sleep 0.1; done
  echo "FALLA: $1: en $2,$3 se esperaba $4 y hay $c"
}
# Busca texto: algún píxel claro dentro de una zona de la pantalla.
espera_blanco() {
  local m
  for _ in $(seq 40); do
    m=$(import -window root -crop "$4+$2+$3" -colorspace Gray -format '%[fx:maxima>0.6]' info:-)
    [ "$m" = 1 ] && return; sleep 0.1
  done
  echo "FALLA: $1: no se ve texto en $4+$2+$3"
}
cierra() {
  tecla Escape; sleep 1
  [ -z "$(titulo)" ] || echo 'FALLA: Esc no cierra'
}

preparar_carpeta() {
  mkdir -p /tmp/fotos; cd /tmp/fotos
  convert -size 3000x2000 xc:'#200000' 'foto 1.jpg'
  convert -size 800x600 xc:none -fill '#0000ff' -draw 'rectangle 0,0 399,599' 'foto 2.png'
  convert -size 1000x500 xc:'#00ff00' 'foto 3.gif'
  convert -size 400x300 xc:'#ffff00' 'foto 4.bmp'
  # Guardada acostada, con la orden EXIF de girarla: roja a la izquierda, debe quedar arriba.
  convert -size 300x600 xc:'#0000ff' \( -size 300x600 xc:'#ff0000' \) +swap +append -quality 95 \
    -sampling-factor 4:4:4 cruda.jpg
  { printf '\xff\xd8\xff\xe1\x00\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0'
    tail -c +3 cruda.jpg; } >'foto 10.jpg'
  rm cruda.jpg; echo 'esto no es una foto' >'foto 11.jpg'; echo nada >notas.txt
  cd /tmp
}

galeria() {
  preparar_carpeta
  (wine zas.exe 'Z:\tmp\fotos\foto 1.jpg' &)
  espera_titulo 'foto 1.jpg - Zas'; espera_color 'foto 1' 960 540 200001
  sleep 2 # la GPU toma el control
  espera_color 'foto 1 con GPU' 960 540 200001
  tecla Right; espera_titulo 'foto 2.png - Zas'
  espera_blanco 'rótulo con el nombre' 760 1000 400x60
  espera_color 'png, mitad pintada' 760 540 0000ff; espera_color 'png, mitad transparente' 1160 540 16181d
  foto galeria-2
  tecla Right; espera_titulo 'foto 3.gif - Zas'; espera_color gif 960 540 00ff00
  tecla Right; espera_titulo 'foto 4.bmp - Zas'; espera_color bmp 960 540 ffff00
  tecla Right; espera_titulo 'foto 10.jpg - Zas'; foto galeria-10
  espera_color 'girada, arriba' 960 300 fe0000; espera_color 'girada, abajo' 960 780 0000fe
  tecla Right; espera_titulo 'foto 11.jpg - Zas'; foto galeria-error
  espera_blanco 'mensaje de error' 560 500 800x80
  tecla Right; espera_titulo 'foto 1.jpg - Zas'
  tecla End; espera_titulo 'foto 11.jpg - Zas'
  tecla Home; espera_titulo 'foto 1.jpg - Zas'
  tecla Left; espera_titulo 'foto 11.jpg - Zas'
  cierra; echo LISTO
}

# Cada R es un cuarto de vuelta horario; al cambiar de foto se vuelve a ver como viene.
girar() {
  mkdir -p /tmp/r; cd /tmp/r
  # Roja a la izquierda, verde arriba a la derecha y azul abajo a la derecha.
  convert -size 3000x2000 xc:'#ff0000' -fill '#00ff00' -draw 'rectangle 1500,0 2999,999' \
    -fill '#0000ff' -draw 'rectangle 1500,1000 2999,1999' -depth 8 PNG24:a.png
  cp /tools/muestras/mueve.gif b.gif
  cd /tmp; (wine zas.exe 'Z:\tmp\r\a.png' &)
  espera_titulo 'a.png - Zas'; sleep 3
  local v x=960 y=540 d=250
  mira() { # rojo, verde y azul: dónde tiene que estar cada uno
    espera_color "$1, rojo" $2 $3 ff0000; espera_color "$1, verde" $4 $5 00ff00; espera_color "$1, azul" $6 $7 0000ff
  }
  mira derecha 710 540 1210 290 1210 790
  tecla r; mira 'un cuarto' 960 290 1160 790 760 790; espera_color 'parada: fondo al costado' 400 540 16181d; foto girar-1
  tecla r; mira 'media vuelta' 1210 540 710 790 710 290
  tecla 1; espera_color 'media vuelta, escala real' 300 200 0000ff; tecla 0
  tecla r; mira 'tres cuartos' 960 790 760 290 1160 290; foto girar-3
  # Hasta el borde: la versión a escala real también tiene que venir girada.
  tecla 1; sleep 1.5; foto girar-3-real; espera_color 'tres cuartos, escala real' 300 200 00ff00
  tecla r; mira 'vuelta entera' 710 540 1210 290 1210 790
  tecla r r r r r; mira 'cinco seguidas' 960 290 1160 790 760 790
  tecla Right; espera_titulo 'b.gif - Zas'; tecla r; espera_alternancia 'gif girado'
  tecla Left; espera_titulo 'a.png - Zas'; mira 'al volver' 710 540 1210 290 1210 790
  xdotool mousemove 960 540 click 3; sleep 0.5; tecla Down Down Down Return; mira 'desde el menú' 960 290 1160 790 760 790
  cierra; echo LISTO
}

# A pantalla completa, un clic en el fondo pasa a la ventana; en la foto o al cerrar el menú, no.
salir() {
  preparar_carpeta
  convert -size 400x300 xc:'#00ffff' /tmp/fotos/chica.png
  (wine zas.exe 'Z:\tmp\fotos\chica.png' &)
  espera_titulo 'chica.png - Zas'; sleep 3
  local completa; completa=$(marco)
  sigue() { sleep 0.8; [ "$(marco)" = "$completa" ] || echo "FALLA: $1: salió de la pantalla completa"; }
  en_ventana() { sleep 0.8; [ "$(marco)" != "$completa" ] || echo "FALLA: $1: sigue a pantalla completa"; }
  xdotool mousemove 960 540 click 1; sigue 'clic en la foto'
  xdotool mousemove 960 540 click --repeat 2 --delay 60 1; sigue 'doble clic en la foto'
  xdotool mousemove 200 200 mousedown 1; for i in 1 2 3 4; do xdotool mousemove $((200 + 20 * i)) 220; sleep .05; done
  xdotool mouseup 1; sigue 'arrastre en el fondo'
  xdotool mousemove 960 540 click 3; sleep 0.6; xdotool mousemove 100 900 click 1; sigue 'clic que cierra el menú'
  sleep 0.5; xdotool mousemove 200 200 click 1; en_ventana 'clic en el fondo'; foto salir-ventana
  xdotool mousemove 960 540; valor modo 'HKCU\Software\Zas' ModoVentana 0x1
  tecla f; sigue 'F vuelve'
  # El segundo clic de un doble clic cae ya en la ventana: no tiene que hacer zoom.
  xdotool mousemove 500 400 click --repeat 2 --delay 60 1; en_ventana 'doble clic en el fondo'; foto salir-doble
  espera_color 'sin zoom' 700 540 16181d; xdotool mousemove 960 540; tecla f; sleep 0.8; tecla Right; tecla End; espera_titulo 'foto 11.jpg - Zas'; sleep 0.5
  xdotool mousemove 960 540 click 1; en_ventana 'clic en un mensaje de error'
  cierra; echo LISTO
}

# Espera a ver los dos colores de una animación que alterna, dos veces cada uno.
espera_alternancia() {
  local i
  for i in 1 2; do espera_color "$1, rojo" 960 540 ff0000; espera_color "$1, verde" 960 540 00ff00; done
}

# El último renglón del menú abre la página de la versión, en el idioma elegido y sin que Zas se cierre.
version() {
  local v; v=$(basename "$(ls /dist/Instalar-Zas-*.exe)" .exe); v=${v#Instalar-Zas-}
  printf '#!/bin/sh\necho "$1" >>/tmp/navegador.txt\n' >/tmp/navegador; chmod +x /tmp/navegador
  wine reg add 'HKCU\Software\Wine\WineBrowser' /v Browsers /d /tmp/navegador /f >/dev/null 2>&1
  local n=0 esperada
  for esperada in "https://zas.centeran.com/version/#$v" "https://zas.centeran.com/es/version/#$v"; do
    n=$((n + 1))
    [ $n = 2 ] && wine reg add 'HKCU\Software\Zas' /v Idioma /t REG_DWORD /d 1 /f >/dev/null 2>&1
    rm -f /tmp/navegador.txt; (wine zas.exe 'Z:\muestras\zas-12mp.jpg' &)
    espera_titulo 'zas-12mp.jpg - Zas'; sleep 0.6
    xdotool mousemove 960 300 click 3; foto "version-menu-$n"; tecla Up Return
    for _ in $(seq 60); do [ -s /tmp/navegador.txt ] && break; sleep 0.1; done
    [ "$(cat /tmp/navegador.txt 2>/dev/null)" = "$esperada" ] || echo "FALLA: se esperaba $esperada y se abrió «$(cat /tmp/navegador.txt 2>/dev/null)»"
    [ -n "$(titulo)" ] || echo 'FALLA: Zas se cerró al ver la versión'
    cierra; reabre
  done
  echo LISTO
}

formatos() {
  mkdir -p /tmp/f; cp /tools/muestras/* /tmp/f/
  # Orden de la carpeta: girada.avif, girada.heic, mueve.gif, mueve.svg, mueve.webp, nada.png, p3.avif,
  # p3.heic, p3.jpg, una-vez.svg, zas.svg
  (wine zas.exe 'Z:\tmp\f\mueve.gif' &)
  espera_titulo 'mueve.gif - Zas'; sleep 2; espera_alternancia gif
  tecla Right; espera_titulo 'mueve.svg - Zas'; espera_alternancia svg
  tecla Right; espera_titulo 'mueve.webp - Zas'; espera_alternancia webp
  tecla 1; espera_alternancia 'webp con zoom'; tecla 0
  # Gris con perfil, transparente a la izquierda: el fondo no puede cambiar de color.
  tecla Right; espera_titulo 'nada.png - Zas'; espera_color 'gris, fondo' 860 540 16181d; espera_color 'gris, foto' 1060 540 808080
  tecla End; espera_titulo 'zas.svg - Zas'; espera_color 'svg, rojo' 600 270 ff0000; espera_color 'svg, azul' 600 810 0000ff; foto formatos-svg
  tecla Left; espera_titulo 'una-vez.svg - Zas'
  tecla Left; espera_titulo 'p3.jpg - Zas'; sleep 0.5; foto formatos-p3
  local c; c=$(color 960 540); case $c in d[012]9[2345]5[abcd]) ;; *) echo "FALLA: perfil P3: $c" ;; esac
  # Wine no trae los códecs: tiene que decir cuáles faltan.
  tecla Home; espera_titulo 'girada.avif - Zas'; espera_blanco 'falta AVIF' 460 480 1000x120; foto formatos-falta-avif
  tecla Right; espera_titulo 'girada.heic - Zas'; foto formatos-falta-heic
  cierra; wine reg add 'HKCU\Software\Zas' /v Idioma /t REG_DWORD /d 1 /f >/dev/null 2>&1
  reabre; (wine zas.exe 'Z:\tmp\f\girada.heic' &) # lo mismo, en español
  espera_titulo 'girada.heic - Zas'; sleep 2; foto formatos-espanol
  xdotool mousemove 960 700 click 3; foto formatos-menu-espanol; tecla Escape; sleep 0.5
  cierra; echo LISTO
}

# Ampliar y cambiar de foto enseguida cancela la versión a escala real; al volver tiene que cargarse igual.
vaiven() {
  mkdir -p /tmp/v; cd /tmp/v
  # Rayas de un píxel: solo a escala real se ven blancas y negras; reducidas son grises.
  convert -size 1x1 xc:black xc:white +append raya.png
  convert -size 6000x4000 tile:raya.png -depth 8 PNG24:a.png; rm raya.png
  convert -size 6000x4000 xc:'#0000ff' -depth 8 PNG24:b.png
  cd /tmp; (wine zas.exe 'Z:\tmp\v\a.png' &)
  local i j par
  for i in $(seq 200); do [ -n "$(titulo)" ] && break; sleep 0.1; done # Wine tarda con 24 MP
  espera_titulo 'a.png - Zas'; sleep 2.5
  for i in 1 2 3 4 5; do
    xdotool key --clearmodifiers --delay $((i * 15)) 1 Right Left 1 Right Left
    espera_titulo 'a.png - Zas'; tecla 1
    for j in $(seq 50); do
      par=$(import -window root -crop 2x1+960+540 -depth 8 rgb:- | od -An -tx1 | tr -d ' \n')
      case $par in 000000ffffff | ffffff000000) break ;; esac; sleep 0.1
    done
    [ "$j" -lt 50 ] || echo "FALLA: vuelta $i: no llegó la escala real ($par)"
    tecla Right; espera_titulo 'b.png - Zas'; espera_color "vuelta $i, la otra" 960 540 0000ff
    tecla Left; espera_titulo 'a.png - Zas'
  done
  foto vaiven; cierra; echo LISTO
}

zoom() {
  (wine zas.exe 'Z:\muestras\zas-24mp.jpg' &)
  espera_titulo 'zas-24mp.jpg - Zas'; sleep 2.5
  foto zoom-ajustada
  espera_color 'ajustada, borde verde' 100 540 16181d
  tecla 1; foto zoom-real 1.5; espera_color 'escala real' 100 540 ff00fe
  xdotool mousemove 960 540 mousedown 1 mousemove 300 300 mouseup 1; foto zoom-arrastrada
  tecla plus plus plus plus plus plus plus; foto zoom-cerca
  xdotool mousemove 300 300 click --repeat 2 --delay 60 1; foto zoom-doble-clic
  xdotool mousemove 1300 760 click 4 click 4 click 4; foto zoom-rueda 1.5
  tecla 0; espera_color 'otra vez ajustada' 100 540 16181d; tecla f; foto zoom-ventana 1.5
  tecla f; foto zoom-completa 1.5
  cierra; echo LISTO
}

bienvenida() {
  (wine zas.exe &)
  for _ in $(seq 100); do [ -n "$(titulo)" ] && break; sleep 0.05; done
  # La animación dura un segundo: se saca una tanda desde que aparece el logo.
  espera_blanco 'logo' 640 300 640x200
  for i in 1 2 3 4; do foto "bienvenida-$i" 0; done
  foto bienvenida-final 1.5
  espera_blanco 'invitación' 640 600 640x100; espera_color 'punto del logo' 963 498 ff4f2e
  xdotool mousemove 960 540 click 1; foto bienvenida-dialogo 2
  tecla Escape; sleep 0.5
  cierra; echo LISTO
}

mediciones() {
  timeout 60 wine medidor.exe --corridas 2 --cuadros; cp -r resultados /salida/
  grep -q 'no apareció' /salida/resultados/medidas.csv && echo 'FALLA: el medidor no vio la foto'
  [ "$(grep -c ';ms\|[0-9]$' /salida/resultados/medidas.csv)" = 7 ] || echo 'FALLA: faltan medidas'
  # El primer punto puede llegar antes. El umbral debe seguir dando la misma medida.
  awk -F';' '
    FNR == 1 { next }
    NR == FNR { ms[$1,$2,$3] = $4; next }
    {
      if (!(($1,$2,$3) in ms)) fallo = 1
      d = $6 - ms[$1,$2,$3]
      if (d < -0.006 || d > 0.006 || $4 > $6 || $5 < 1 || $7 < 25 || $8 < $6) fallo = 1
      delete ms[$1,$2,$3]
    }
    END { for (i in ms) fallo = 1; exit fallo }
  ' /salida/resultados/{medidas,cuadros}.csv || echo 'FALLA: no coinciden los cuadros con las medidas'
  cat /salida/resultados/etapas-*.txt; echo LISTO
}

apertura() {
  xdotool mousemove 1500 850
  # Lenta a propósito, para poder fotografiarla.
  (wine zas.exe --efecto 6000 'Z:\muestras\zas-24mp.jpg' &)
  for _ in $(seq 100); do [ "$(color 1500 850)" != 000000 ] && break; sleep 0.05; done
  for i in 1 2 3 4 5; do foto "apertura-$i" 0.3; done
  espera_titulo 'zas-24mp.jpg - Zas'; sleep 5
  foto apertura-final; espera_color 'foto en su lugar' 960 540 ff00fe
  tecla e; foto apertura-tecla 0.5; espera_blanco 'rótulo del efecto' 760 1000 400x60
  valor efecto_encendido 'HKCU\Software\Zas' EfectoApertura 0x1
  tecla e; sleep 0.5; valor efecto_apagado 'HKCU\Software\Zas' EfectoApertura 0x0
  cierra; echo LISTO
}

# Posición y tamaño de la ventana de Zas, tal como los ve X11.
marco() { xdotool search --name 'Zas$' getwindowgeometry 2>/dev/null | tr -d '\n' | sed 's/Window [0-9]*//'; }

# Con un programa recién cerrado, Wine apaga su servidor y lo que se abra ahí puede no aparecer.
reabre() { wineserver -w; }
ventana() {
  preparar_carpeta; local antes despues
  (wine zas.exe 'Z:\tmp\fotos\foto 1.jpg' &)
  espera_titulo 'foto 1.jpg - Zas'; espera_blanco 'aviso del primer uso' 560 1000 800x60; sleep 2
  tecla f; sleep 1; foto ventana-1; antes=$(marco)
  espera_color 'fondo detrás de la ventana' 20 20 000000
  xdotool mousemove 960 540 mousedown 1; sleep .2
  for i in 1 2 3 4 5 6; do xdotool mousemove $((960 + 30 * i)) $((540 + 15 * i)); sleep .05; done
  xdotool mouseup 1; sleep .5; despues=$(marco); foto ventana-movida
  [ "$antes" != "$despues" ] || echo "FALLA: no se movió: $antes"
  cierra; valor modo 'HKCU\Software\Zas' ModoVentana 0x1
  reabre; (wine zas.exe 'Z:\tmp\fotos\foto 1.jpg' &)
  espera_titulo 'foto 1.jpg - Zas'; sleep 2
  [ "$(marco)" = "$despues" ] || echo "FALLA: reabrió en $(marco) y estaba en $despues"
  # El menú: quinta opción, color del fondo, blanco.
  xdotool mousemove 960 540 click 3; foto ventana-menu
  tecla Down; tecla Down; tecla Down; tecla Down; tecla Down; tecla Right; foto ventana-submenu 0.4
  tecla Down; tecla Down; tecla Down; tecla Return; sleep 1; foto ventana-blanca
  valor color 'HKCU\Software\Zas' ColorFondo 0xffffff
  tecla f; sleep 1; espera_color 'fondo blanco' 20 540 ffffff
  cierra; valor modo 'HKCU\Software\Zas' ModoVentana 0x0
  wine reg add 'HKCU\Software\Zas' /v Transparencia /t REG_DWORD /d 40 /f >/dev/null 2>&1
  reabre; (wine zas.exe 'Z:\tmp\fotos\foto 1.jpg' &) # Wine no tiene compositor: opaca, pero anda
  espera_titulo 'foto 1.jpg - Zas'; sleep 2; espera_color 'sin compositor' 960 540 200001
  cierra; echo LISTO
}

# Comprueba un valor del registro; «-» es el valor por defecto de la clave.
valor() {
  local v; [ "$3" = - ] && v=(/ve) || v=(/v "$3")
  wine reg query "$2" "${v[@]}" 2>/dev/null | tr -d '\r' | grep -qF -- "$4" ||
    echo "FALLA: $1: $2\\$3 no contiene $4"
}
no_existe() { ! wine reg query "$@" >/dev/null 2>&1 || echo "FALLA: quedó $*"; }

instalador() {
  preparar_carpeta
  wine reg add 'HKCU\Software\Classes\.png\OpenWithProgids' /v Otro.Visor /f >/dev/null 2>&1
  # Con ventanas: componentes, avance y final.
  (wine instalar.exe &)
  for _ in $(seq 100); do xdotool search --name '^Zas' >/dev/null 2>&1 && break; sleep 0.1; done
  foto instalador-1 1; tecla Return; foto instalador-2 3
  xdotool search --name '^Zas' windowkill %@ 2>/dev/null; wineserver -k; sleep 1

  timeout 30 wine instalar.exe /S /EFECTO=1
  local dir="$HOME/.wine/drive_c/users/$(whoami 2>/dev/null || echo "$USER")/AppData/Local/Programs/Zas"
  [ -f "$dir/zas.exe" ] || dir=$(dirname "$(find "$HOME/.wine/drive_c/users" -name zas.exe | head -1)")
  ls "$dir"
  for f in zas.exe LICENCIAS.txt Desinstalar.exe; do [ -f "$dir/$f" ] || echo "FALLA: falta $f"; done
  local c='HKCU\Software\Classes' x
  for x in jpg:JPEG jpeg:JPEG png:PNG webp:WebP gif:GIF bmp:BMP heic:HEIC hif:HEIC avif:AVIF svg:SVG; do
    valor abrir-con "$c\\.${x%:*}\\OpenWithProgids" "Zas.${x#*:}" "Zas.${x#*:}"
    valor capacidad 'HKCU\Software\Zas\Capabilities\FileAssociations' ".${x%:*}" "Zas.${x#*:}"
    valor orden "$c\\Zas.${x#*:}\\shell\\open\\command" - '\zas.exe" "%1"'
  done
  valor registrada 'HKCU\Software\RegisteredApplications' Zas 'Software\Zas\Capabilities'
  valor efecto 'HKCU\Software\Zas' EfectoApertura 0x1

  # Abrir por el tipo registrado, como hace el Explorador cuando Zas es el predeterminado.
  # Wine no suma a HKCR las clases del usuario y Windows sí: se copian tal cual a donde las lee.
  wine reg copy "$c\\Zas.JPEG" 'HKLM\Software\Classes\Zas.JPEG' /s /f >/dev/null 2>&1
  (wine start /progIDOpen Zas.JPEG 'Z:\tmp\fotos\foto 1.jpg' >/dev/null 2>&1 &)
  espera_titulo 'foto 1.jpg - Zas'; sleep 2

  # Reinstalar con el visor abierto: lo cierra y conserva la preferencia.
  timeout 30 wine instalar.exe /S; [ -z "$(titulo)" ] || echo 'FALLA: no cerró Zas'
  valor 'efecto conservado' 'HKCU\Software\Zas' EfectoApertura 0x1

  timeout 30 wine "$dir/Desinstalar.exe" /S; sleep 3
  [ ! -e "$dir" ] || echo "FALLA: quedó $(ls "$dir")"
  no_existe 'HKCU\Software\Zas'; no_existe "$c\\Zas.JPEG"; no_existe "$c\\Applications\\zas.exe"
  no_existe 'HKCU\Software\RegisteredApplications' /v Zas
  no_existe "$c\\.png\\OpenWithProgids" /v Zas.PNG
  valor 'lo ajeno sigue' "$c\\.png\\OpenWithProgids" Otro.Visor Otro.Visor
  echo LISTO
}
