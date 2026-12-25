/// Izquierda, arriba, ancho y alto.
pub type Rectangulo = (f64, f64, f64, f64);

/// Qué parte de la foto se ve y a qué tamaño. Las medidas están en píxeles de pantalla.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vista {
    ventana: (f64, f64),
    foto: (f64, f64),
    /// Píxeles de pantalla por píxel de la foto.
    escala: f64,
    /// Dónde cae la esquina superior izquierda de la foto.
    origen: (f64, f64),
    ajustada: bool,
}

const ESCALA_MAXIMA: f64 = 32.0;

impl Vista {
    pub fn nueva(ventana: (usize, usize), foto: (usize, usize)) -> Self {
        let mut v = Self {
            ventana: (ventana.0.max(1) as f64, ventana.1.max(1) as f64),
            foto: (foto.0.max(1) as f64, foto.1.max(1) as f64),
            escala: 1.0,
            origen: (0.0, 0.0),
            ajustada: true,
        };
        v.ajustar();
        v
    }

    /// La foto completa, sin ampliar las que son más chicas que la ventana.
    pub fn ajustar(&mut self) {
        self.escala = self.escala_ajustada();
        self.ajustada = true;
        self.acomodar();
    }

    pub fn esta_ajustada(&self) -> bool {
        self.ajustada
    }

    pub fn escala(&self) -> f64 {
        self.escala
    }

    /// Lugar que ocupa la foto en la ventana; puede sobresalir.
    pub fn rectangulo(&self) -> Rectangulo {
        (self.origen.0, self.origen.1, self.foto.0 * self.escala, self.foto.1 * self.escala)
    }

    pub fn cae_en_la_foto(&self, (x, y): (f64, f64)) -> bool {
        let (izquierda, arriba, ancho, alto) = self.rectangulo();
        (izquierda..izquierda + ancho).contains(&x) && (arriba..arriba + alto).contains(&y)
    }

    /// Cambia la escala dejando quieto el punto de la foto que está bajo el cursor.
    pub fn escalar_en(&mut self, punto: (f64, f64), escala: f64) {
        let minima = self.escala_ajustada();
        let nueva = escala.clamp(minima, ESCALA_MAXIMA.max(minima));
        let razon = nueva / self.escala;
        self.origen.0 = punto.0 - (punto.0 - self.origen.0) * razon;
        self.origen.1 = punto.1 - (punto.1 - self.origen.1) * razon;
        self.escala = nueva;
        self.ajustada = nueva <= minima;
        self.acomodar();
    }

    pub fn arrastrar(&mut self, dx: f64, dy: f64) {
        self.origen.0 += dx;
        self.origen.1 += dy;
        self.acomodar();
    }

    pub fn cambiar_ventana(&mut self, ventana: (usize, usize)) {
        let antes = self.ventana;
        self.ventana = (ventana.0.max(1) as f64, ventana.1.max(1) as f64);
        if self.ajustada || self.escala < self.escala_ajustada() {
            self.ajustar();
        } else {
            self.arrastrar((self.ventana.0 - antes.0) / 2.0, (self.ventana.1 - antes.1) / 2.0);
        }
    }

    fn escala_ajustada(&self) -> f64 {
        (self.ventana.0 / self.foto.0).min(self.ventana.1 / self.foto.1).min(1.0)
    }

    /// Centra lo que sobra de ventana y no deja que la foto se despegue de los bordes.
    fn acomodar(&mut self) {
        let eje = |origen: f64, foto: f64, ventana: f64| {
            if foto <= ventana {
                ((ventana - foto) / 2.0).floor()
            } else {
                origen.clamp(ventana - foto, 0.0)
            }
        };
        self.origen = (
            eje(self.origen.0, self.foto.0 * self.escala, self.ventana.0),
            eje(self.origen.1, self.foto.1 * self.escala, self.ventana.1),
        );
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cerca(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn empieza_completa_y_centrada() {
        let v = Vista::nueva((1920, 1080), (6000, 4000));
        assert_eq!(v.rectangulo(), (150.0, 0.0, 1620.0, 1080.0));
        let chica = Vista::nueva((1920, 1080), (100, 100));
        assert_eq!(chica.rectangulo(), (910.0, 490.0, 100.0, 100.0));
    }

    #[test]
    fn el_punto_bajo_el_cursor_no_se_mueve() {
        let mut v = Vista::nueva((1920, 1080), (6000, 4000));
        v.escalar_en((960.0, 540.0), 1.0);
        let punto = (700.0, 300.0);
        let en_foto = |v: &Vista| {
            let r = v.rectangulo();
            ((punto.0 - r.0) / v.escala(), (punto.1 - r.1) / v.escala())
        };
        let antes = en_foto(&v);
        v.escalar_en(punto, 2.5);
        let despues = en_foto(&v);
        assert!(cerca(antes.0, despues.0) && cerca(antes.1, despues.1));
        assert!(!v.esta_ajustada());
    }

    #[test]
    fn respeta_los_limites() {
        let mut v = Vista::nueva((1000, 1000), (4000, 2000));
        v.escalar_en((0.0, 0.0), 0.0001);
        assert!(v.esta_ajustada());
        v.escalar_en((500.0, 500.0), 1.0);
        v.arrastrar(1e9, -1e9);
        assert_eq!(v.rectangulo(), (0.0, -1000.0, 4000.0, 2000.0));
        v.escalar_en((0.0, 0.0), 1e9);
        assert_eq!(v.escala(), ESCALA_MAXIMA);
        v.cambiar_ventana((0, 0));
        assert!(v.escala().is_finite());
    }
}
