from dataclasses import dataclass

from city_registry import DATA

SKIPPED = {
    "ground_cover (areia da praia)": "cidade do interior, sem praia",
    "water/shoreline.py": "cidade do interior, sem linha de costa",
    "water/download.py": "grade de tipos do GEBCO só serve à água do planeta",
    "terrain/ground/false_hills.py": "o GEDTM30 já é um modelo do chão sem os prédios",
    "terrain/ground/verify.py": "confere contra serviços da Prefeitura do Recife",
}


@dataclass(frozen=True)
class Step:
    id: str
    subject: str
    command: tuple[str, ...]
    after: tuple[str, ...] = ()
    repeat_while: str = ""


def steps_of(city: str) -> list[Step]:
    region = ("--region", city)
    dataset = ("--dataset", city)
    work = str(DATA / "work" / city)
    step = Step
    return [
        step("relief.download", "terrain", ("terrain/regional/download.py", city)),
        step("relief.build", "terrain", ("terrain/regional/build.py", city), ("relief.download",)),
        step("relief.verify", "terrain", ("terrain/regional/verify.py", city), ("relief.build",)),
        step("water.build", "water", ("water/build.py", city), ("relief.verify",)),
        step("water.verify", "water", ("water/verify.py", city), ("water.build",)),
        step("rivers.download", "rivers", ("rivers/download.py", *dataset)),
        step("rivers.build", "rivers", ("rivers/build.py", *dataset), ("rivers.download",)),
        step("rivers.verify", "rivers", ("rivers/verify.py", *dataset), ("rivers.build",)),
        step("streets.download", "streets", ("streets/download.py", *region)),
        step("streets.build", "streets", ("streets/build.py", *region),
             ("streets.download", "buildings.verify")),
        step("streets.verify", "streets", ("streets/verify.py", *region), ("streets.build",)),
        step("streets.profile", "streets", ("streets/publish_profile.py", city, work),
             ("streets.verify", "water.verify")),
        step("streets.coverage", "streets", ("streets/coverage.py", *region), ("streets.profile",)),
        step("buildings.download", "buildings", ("buildings/download.py", *region)),
        step("buildings.build", "buildings", ("buildings/build.py", *region), ("buildings.download",)),
        step("buildings.verify", "buildings", ("buildings/verify.py", *region), ("buildings.build",)),
        step("heights.sample", "buildings", ("building_heights/sample.py", *region), ("buildings.verify",),
             "'later': [1-9]|'failed': [1-9]"),
        step("heights.calibrate", "buildings", ("building_heights/calibrate.py", *region), ("heights.sample",)),
        step("heights.build", "buildings", ("building_heights/build.py", *region),
             ("heights.calibrate", "streets.profile"), "Rode de novo"),
        step("heights.verify", "buildings", ("building_heights/verify.py", *region), ("heights.build",)),
        step("colors.scenes", "building_colors", ("building_colors/find_scenes.py", *region)),
        step("colors.tagged", "building_colors", ("building_colors/tagged.py", *region), ("buildings.verify",)),
        step("colors.reference", "building_colors",
             ("building_colors/reference.py", *region, "--cache", f"{work}/colors"), ("colors.scenes",)),
        step("colors.sample", "building_colors",
             ("building_colors/sample.py", *region, "--cache", f"{work}/colors"),
             ("colors.reference", "heights.build")),
        step("colors.build", "building_colors",
             ("building_colors/build.py", *region, "--cache", f"{work}/colors"),
             ("colors.sample", "colors.tagged")),
        step("colors.verify", "building_colors", ("building_colors/verify.py", *region), ("colors.build",)),
        step("trees.download", "vegetation", ("vegetation/download.py", *region)),
        step("trees.build", "vegetation", ("vegetation/build.py", *region),
             ("trees.download", "streets.profile", "heights.build", "water.verify", "rivers.verify")),
        step("trees.verify", "vegetation", ("vegetation/verify.py", *region), ("trees.build",)),
        step("airports.download", "airports", ("airports/download.py", *region)),
        step("airports.build", "airports", ("airports/build.py", *region), ("airports.download",)),
        step("airports.verify", "airports", ("airports/verify.py", *region), ("airports.build",)),
        step("places.download", "landmarks", ("landmarks/download.py", *region)),
        step("places.build", "landmarks", ("landmarks/build.py", *region), ("places.download", "streets.download")),
        step("places.verify", "landmarks", ("landmarks/verify.py", *region), ("places.build",)),
        step("centre.download", "city_details", ("city_details/download.py", *region)),
        step("centre.inputs", "city_details", ("city_details/inland_sources.py", *region),
             ("centre.download", "streets.profile", "heights.build")),
        *(step(f"centre.{part}", "city_details", ("city_details/street_furniture.py", *region, "--step", part),
               ("centre.inputs",)) for part in ("posts0", "posts1", "posts2", "roadside")),
        step("centre.join", "city_details", ("city_details/street_furniture.py", *region, "--step", "join"),
             ("centre.posts0", "centre.posts1", "centre.posts2", "centre.roadside")),
        step("centre.build", "city_details", ("city_details/build.py", *region), ("centre.join",)),
        step("centre.verify", "city_details", ("city_details/verify.py", *region), ("centre.build",)),
        step("ground_color.build", "ground_color", ("ground_color/inland.py", city, work),
             ("trees.download", "heights.build", "colors.reference")),
        step("ground_color.verify", "ground_color", ("ground_color/verify.py", *region), ("ground_color.build",)),
        step("railways.download", "railways", ("railways/download.py", *region)),
        step("railways.build", "railways", ("railways/build.py", *region), ("railways.download", "buildings.verify")),
        step("railways.verify", "railways", ("railways/verify.py", *region), ("railways.build",)),
        step("lots.download", "lots", ("lots/download.py", *region)),
        step("lots.build", "lots", ("lots/build.py", *region), ("lots.download", "heights.build"),
             "Rode de novo|Faltam"),
        step("lots.verify", "lots", ("lots/verify.py", *region), ("lots.build",)),
    ]
