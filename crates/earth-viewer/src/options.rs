use std::path::PathBuf;

use earth_core::solar::{Body, FIRST_VALID_YEAR, LAST_VALID_YEAR};
use earth_core::time::{CivilTime, Instant};

use crate::body_style;
use crate::camera::CameraMode;
use crate::car::CarView;
use crate::format::check_destination;
use crate::helicopter::{DEFAULT_HEIGHT_M, DEFAULT_SPEED_KM_H, HEIGHTS_M, SPEEDS_KM_H};
use crate::places::{Place, search};
use crate::settings::{Choice, Profile, TEXT_SIZES};

const DEFAULT_SIZE: (u32, u32) = (1600, 1000);
const WIDTH_STEP: u32 = 64;

pub const USAGE: &str = "Uso: earth-viewer [opções]
  --lat <graus>          latitude inicial, de -90 a 90
  --lon <graus>          longitude inicial, de -180 a 180
  --alt <metros>         altitude da câmera acima do nível do mar
  --tilt <graus>         inclinação da câmera, 0 olha para baixo, máximo 85
  --heading <graus>      rumo da câmera, 0 é o norte
  --exaggeration <fator> exagero vertical do relevo, de 1 a 50
  --time <AAAA-MM-DDTHH:MM> data e hora UTC fixas
  --mode <modo>          orbit (órbita), free (voo livre), ground (pessoa caminhando)
                         helicopter (helicóptero) ou car (carro)
  --car-view <vista>     seat (banco do motorista) ou behind (atrás do carro)
  --agl <metros>         altura do helicóptero acima do chão, de 5 a 5000
  --speed <km/h>         velocidade do helicóptero, de 10 a 1000
  --place <nome>         lugar da lista, por exemplo noronha
  --focus <astro>        sun, mercury, venus, earth, moon, mars, jupiter, saturn,
                         uranus, neptune ou system (sistema inteiro)
  --quality <nível>      low (desempenho), medium (equilibrado), high (qualidade),
                         max (máximo realismo) ou auto (automático); vale só
                         nesta execução e não é salvo
  --settings             abre o painel de configurações
  --text-size <%>        tamanho do texto: 90, 100, 125 ou 150
  --size <LxA>           tamanho da imagem do --screenshot, padrão 1600x1000
  --search <texto>       abre a busca de lugares com o texto
  --no-facades           desliga as fachadas ilustrativas dos prédios
  --screenshot <arquivo.png> salva uma imagem e encerra
  --render-scale <%>     fixa a resolução da cena antes da ampliação (50 a 100)
  --benchmark            mede o tempo de quadro sem abrir janela e encerra
  --help                 mostra esta ajuda";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    Body(Body),
    System,
}

#[derive(Debug)]
pub struct Options {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude: f64,
    pub tilt: f64,
    pub heading: f64,
    pub exaggeration: f64,
    pub time: Option<Instant>,
    pub focus: Option<Focus>,
    pub screenshot: Option<PathBuf>,
    pub mode: CameraMode,
    pub car_view: CarView,
    pub height_above_ground: f64,
    pub speed: f64,
    pub place: Option<&'static Place>,
    pub benchmark: bool,
    pub shows_facades: bool,
    pub quality: Option<Profile>,
    pub shows_settings: bool,
    pub text_size: Option<u32>,
    pub size: (u32, u32),
    pub render_scale: Option<f64>,
    pub help: bool,
    pub search: Option<String>,
}

impl Options {
    pub fn parse(arguments: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut options = Self {
            latitude: -15.0,
            longitude: -50.0,
            altitude: 2.0e7,
            tilt: 0.0,
            heading: 0.0,
            exaggeration: 1.0,
            time: None,
            focus: None,
            screenshot: None,
            mode: CameraMode::Orbit,
            car_view: CarView::default(),
            height_above_ground: DEFAULT_HEIGHT_M,
            speed: DEFAULT_SPEED_KM_H,
            place: None,
            benchmark: false,
            shows_facades: true,
            quality: None,
            shows_settings: false,
            text_size: None,
            size: DEFAULT_SIZE,
            render_scale: None,
            help: false,
            search: None,
        };
        let mut arguments = arguments;
        while let Some(name) = arguments.next() {
            if name == "--help" {
                options.help = true;
                continue;
            }
            if name == "--no-facades" {
                options.shows_facades = false;
                continue;
            }
            if name == "--settings" {
                options.shows_settings = true;
                continue;
            }
            if name == "--benchmark" {
                options.benchmark = true;
                continue;
            }
            let mut value = || {
                arguments
                    .next()
                    .ok_or_else(|| format!("Falta o valor da opção {name}"))
            };
            match name.as_str() {
                "--lat" => options.latitude = number(&name, &value()?)?,
                "--lon" => options.longitude = number(&name, &value()?)?,
                "--alt" => options.altitude = number(&name, &value()?)?,
                "--tilt" => options.tilt = number(&name, &value()?)?,
                "--heading" => options.heading = number(&name, &value()?)?,
                "--exaggeration" => options.exaggeration = number(&name, &value()?)?,
                "--time" => options.time = Some(parse_time(&value()?)?),
                "--mode" => options.mode = parse_mode(&value()?)?,
                "--car-view" => options.car_view = parse_car_view(&value()?)?,
                "--agl" => options.height_above_ground = number(&name, &value()?)?,
                "--speed" => options.speed = number(&name, &value()?)?,
                "--place" => options.place = Some(parse_place(&value()?)?),
                "--quality" => options.quality = Some(parse_quality(&value()?)?),
                "--text-size" => options.text_size = Some(parse_text_size(&value()?)?),
                "--size" => options.size = parse_size(&value()?)?,
                "--render-scale" => options.render_scale = Some(number(&name, &value()?)?),
                "--focus" => options.focus = Some(parse_focus(&value()?)?),
                "--search" => options.search = Some(value()?),
                "--screenshot" => options.screenshot = Some(value()?.into()),
                _ => return Err(format!("Opção desconhecida: {name}")),
            }
        }
        check_destination(options.latitude, options.longitude, Some(options.altitude))?;
        if !(0.0..=85.0).contains(&options.tilt) {
            return Err("A inclinação deve ficar entre 0 e 85".to_owned());
        }
        if !(1.0..=50.0).contains(&options.exaggeration) {
            return Err("O exagero vertical deve ficar entre 1 e 50".to_owned());
        }
        if !HEIGHTS_M.contains(&options.height_above_ground) {
            return Err("A altura do helicóptero deve ficar entre 5 e 5000 metros".to_owned());
        }
        if !SPEEDS_KM_H.contains(&options.speed) {
            return Err("A velocidade do helicóptero deve ficar entre 10 e 1000 km/h".to_owned());
        }
        if options
            .render_scale
            .is_some_and(|percent| !(50.0..=100.0).contains(&percent))
        {
            return Err("A resolução deve ficar entre 50 e 100 por cento".to_owned());
        }
        Ok(options)
    }
}

fn number(name: &str, text: &str) -> Result<f64, String> {
    text.replace(',', ".")
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())
        .ok_or_else(|| format!("Valor inválido para {name}: {text}"))
}

fn parse_mode(text: &str) -> Result<CameraMode, String> {
    match text {
        "orbit" => Ok(CameraMode::Orbit),
        "free" => Ok(CameraMode::Free),
        "ground" => Ok(CameraMode::Ground),
        "helicopter" => Ok(CameraMode::Helicopter),
        "car" => Ok(CameraMode::Car),
        _ => Err(format!("Modo de câmera desconhecido: {text}")),
    }
}

fn parse_car_view(text: &str) -> Result<CarView, String> {
    match text {
        "seat" => Ok(CarView::Seat),
        "behind" => Ok(CarView::Behind),
        _ => Err(format!("Vista do carro desconhecida: {text}")),
    }
}

fn parse_place(text: &str) -> Result<&'static Place, String> {
    search(text)
        .first()
        .copied()
        .ok_or_else(|| format!("Lugar desconhecido: {text}"))
}

fn parse_quality(text: &str) -> Result<Profile, String> {
    let key = match text {
        "low" => "performance",
        "medium" => "balanced",
        "high" => "quality",
        "max" => "maximum",
        "auto" => "automatic",
        _ => "",
    };
    Profile::from_key(key).ok_or_else(|| format!("Qualidade desconhecida: {text}"))
}

fn parse_text_size(text: &str) -> Result<u32, String> {
    text.parse()
        .ok()
        .filter(|size| TEXT_SIZES.contains(size))
        .ok_or_else(|| format!("Tamanho de texto inválido: {text}"))
}

fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let is_valid = |(width, height): &(u32, u32)| {
        (640..=3840).contains(width)
            && width.is_multiple_of(WIDTH_STEP)
            && (360..=2160).contains(height)
    };
    text.split_once('x')
        .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)))
        .filter(is_valid)
        .ok_or_else(|| format!("Tamanho de imagem inválido: {text}"))
}

fn parse_focus(text: &str) -> Result<Focus, String> {
    match text {
        "system" => Ok(Focus::System),
        _ => body_style::from_option(text)
            .map(Focus::Body)
            .ok_or_else(|| format!("Astro desconhecido: {text}")),
    }
}

fn parse_time(text: &str) -> Result<Instant, String> {
    let invalid = || format!("Data inválida: {text}. Use o formato 2026-06-21T12:00");
    let fields: Vec<u32> = text
        .split(['-', 'T', ':'])
        .map(|field| field.parse().ok())
        .collect::<Option<_>>()
        .ok_or_else(invalid)?;
    let [year, month, day, hour, minute] = fields[..] else {
        return Err(invalid());
    };
    let civil = CivilTime {
        year: i64::from(year),
        month,
        day,
        hour,
        minute,
    };
    if !(1..=12).contains(&month) || day > 31 || Instant::from_civil(civil).civil() != civil {
        return Err(invalid());
    }
    if !(FIRST_VALID_YEAR..=LAST_VALID_YEAR).contains(&civil.year) {
        return Err(format!(
            "O ano deve ficar entre {FIRST_VALID_YEAR} e {LAST_VALID_YEAR}"
        ));
    }
    Ok(Instant::from_civil(civil))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Options, String> {
        Options::parse(text.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn reads_all_options() {
        let options = parse(
            "--lat -8.05 --lon -34.9 --alt 5000 --tilt 60 --time 2026-06-21T12:00 --screenshot a.png",
        )
        .unwrap();
        assert_eq!((options.latitude, options.longitude), (-8.05, -34.9));
        assert_eq!((options.altitude, options.tilt), (5000.0, 60.0));
        assert_eq!(options.screenshot, Some("a.png".into()));
        assert_eq!(options.time.unwrap().civil().month, 6);
    }

    #[test]
    fn the_saved_quality_stays_unless_the_command_line_chooses() {
        assert_eq!(parse("").unwrap().quality, None);
        let chosen = parse("--quality high").unwrap();
        assert_eq!(chosen.quality, Some(Profile::Quality));
        let automatic = parse("--quality auto").unwrap();
        assert_eq!(automatic.quality, Some(Profile::Automatic));
    }

    #[test]
    fn reads_the_options_of_the_panel_and_of_the_image() {
        let options = parse("--settings --text-size 150 --size 1280x720").unwrap();
        assert!(options.shows_settings);
        assert_eq!((options.text_size, options.size), (Some(150), (1280, 720)));
    }

    #[test]
    fn helicopter_has_default_height_and_speed() {
        let options = parse("--mode helicopter").unwrap();
        assert_eq!(options.mode, CameraMode::Helicopter);
        assert_eq!((options.height_above_ground, options.speed), (50.0, 150.0));
        let options = parse("--mode helicopter --agl 80 --speed 200").unwrap();
        assert_eq!((options.height_above_ground, options.speed), (80.0, 200.0));
    }

    #[test]
    fn rejects_invalid_options() {
        for text in [
            "--lat",
            "--lat abc",
            "--lat 95",
            "--unknown 1",
            "--tilt 90",
            "--time 2026-02-30T00:00",
            "--time 2200-01-01T00:00",
            "--exaggeration 0",
            "--focus pluto",
            "--mode sideways",
            "--car-view roof",
            "--place atlantis",
            "--agl 1",
            "--speed 5000",
            "--quality ultra",
            "--text-size 200",
            "--size 1281x720",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }
}
