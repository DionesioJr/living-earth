STOREY_M = 4.4


def floor(height_m: float, opening: str = "none", fill: str = "glass", width_m: float = 0.0,
          sill_m: float = 0.0, top_m: float = 0.0, **dressing) -> dict:
    return {"height_m": height_m, "opening": opening, "fill": fill, "width_m": width_m,
            "sill_m": sill_m, "top_m": top_m, **dressing}


def style(colors: dict, bay_m: float, floors: list, cornices: bool = True, **extra) -> dict:
    return {**colors, "bay_m": bay_m, "cornices": cornices, "floors": floors, **extra}


def sobrado(wall: str, trim: str, frame: str, storeys: int, rail: str = "#2a2a2e", balcony: str = "each",
            top: str = "rect", width: float = 1.15, balustrade: bool = False) -> dict:
    colors = {"wall": wall, "trim": trim, "frame": frame, "plinth": "#8b857a", "rail": rail}
    floors = [floor(4.8, "arch", "door", max(width, 1.35), 0.05, 4.0)]
    for level in range(1, storeys):
        if level == 1:
            floors.append(floor(STOREY_M, "rect", "glass", width, 0.05, 3.4, balcony=balcony, crown="arc"))
        elif level == storeys - 1:
            floors.append(floor(STOREY_M, top, "glass", width, 0.6, 3.4))
        else:
            floors.append(floor(STOREY_M, "rect", "shutter", width, 0.05, 3.3, balcony="each"))
    return style(colors, 2.2, floors, parapet_m=1.0, plinth_m=0.5, pilasters=True, balustrade=balustrade)


def part(colors: dict) -> dict:
    return style(colors, 3.0, [floor(4.0)], parapet_m=0.4)


def dome(shape: str, color: str, drum: str, radius_m: float, **extra) -> dict:
    return {"shape": shape, "color": color, "drum": drum, "radius_m": radius_m, **extra}
