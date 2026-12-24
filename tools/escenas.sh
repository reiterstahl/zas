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
  timeout 60 wine medidor.exe --corridas 2; cp -r resultados /salida/
  grep -q 'no apareció' /salida/resultados/medidas.csv && echo 'FALLA: el medidor no vio la foto'
  [ "$(grep -c ';ms\|[0-9]$' /salida/resultados/medidas.csv)" = 5 ] || echo 'FALLA: faltan medidas'
  cat /salida/resultados/etapas-*.txt; echo LISTO
}
