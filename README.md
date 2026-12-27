# Earth

**English** | [Português (Brasil)](./README.pt-BR.md)

A true-scale, ultra-realistic digital replica of planet Earth, built entirely from existing public data and explorable by anyone, in any way: walking, driving, sailing, flying, diving or orbiting.

![The planet seen from space, with the clouds and the light of the moment](./docs/images/planet.jpg)

> Status: in active development. The viewer runs on Windows and works fully offline once the data is on disk.

| | |
|---|---|
| ![Marco Zero square by day](./docs/images/marco_zero_day.jpg) | ![Marco Zero square at night](./docs/images/marco_zero_night.jpg) |
| Marco Zero, Recife, at eye level | The same square at night, with its floodlights |
| ![Recife from above](./docs/images/recife.jpg) | ![Mouth of the Timbó river](./docs/images/timbo_mouth.jpg) |
| Old Recife and the reef that names the city | Mouth of the Timbó river, in Maria Farinha |

Images made by the program itself, with no retouching. Map data: © OpenStreetMap contributors, Overture Maps Foundation, Copernicus, NOAA, GEBCO, GeoNames and Prefeitura do Recife.

## What Works Today

- **The whole planet:** relief of land and ocean floor, coastlines, rivers, lakes, 53 million km of roads, 2 million traffic lights and a search with millions of places.
- **The sky as it is:** Sun, Moon, stars, planets and tides for the date and time, clouds and snow from the NOAA forecast.
- **Detailed regions in Pernambuco, Brazil:** buildings, trees, streets with sidewalks, street furniture, railways and the real colour of the ground around Recife. João Pessoa, Rio de Janeiro and Fernando de Noronha have part of it.
- **Ways to look:** orbit, free flight, helicopter and walking, with collision against ground and buildings.
- **What is estimated says so on screen:** where there is no measurement, facades, plants and heights are illustrative.

## Running It

You need [Rust](https://rustup.rs) (stable) and a graphics card with Vulkan. Python scripts run with [uv](https://docs.astral.sh/uv/).

```sh
cargo run --release -p earth-viewer
```

The map data is **not in this repository** (about 9 GB). A package with the data ready to download is being prepared. Until then the `pipelines/` folder has the scripts that download and generate each layer from the public sources, one folder per subject, and `pipelines/city_standard.toml` lists the steps a city needs.

| Folder | What it holds |
|---|---|
| `crates/earth-core` | Geodesy, time, terrain, tiles, data formats and generators of geometry |
| `crates/earth-viewer` | The program: rendering, camera, interface and sound |
| `pipelines` | Scripts that turn public data into the files the program reads |
| `assets` | Textures, plants, sounds and the licence of each one |

Run `earth-viewer --help` for the options, F9 inside the program for the settings and F1 for the credits.

## Vision

- **Real proportions.** The planet is modeled on the WGS84 ellipsoid (equatorial radius 6,378,137 m). One unit in the engine is one meter in the real world.
- **Real coordinates.** Every object, camera and vehicle is positioned by latitude, longitude and altitude. Any place on Earth can be reached by entering its coordinates.
- **Real data.** Terrain, ocean floor, imagery, buildings, vegetation, weather and wind come from public satellite and open geospatial datasets. Procedural generation from this data is the baseline everywhere on the planet. Selected regions can be enriched with our own models, which replace the generated ones while keeping each object's geographic identity.
- **Ultra-realistic.** Physically based rendering, atmospheric scattering, volumetric clouds, dynamic ocean, day/night cycle and live weather.
- **Explore any way.** From the deep ocean floor to low orbit, with a transport mode for each.

## Ways to Explore

| Mode | Range | Notes |
|---|---|---|
| On foot | Ground level | First-person, collision with terrain and buildings |
| Ground vehicles | Road network | Cars, bikes, trains following real roads and rails (OpenStreetMap) |
| Boats | Oceans, rivers, lakes | Buoyancy driven by wave and current data |
| Aircraft | 0 to ~20 km | Planes, helicopters, gliders, with real wind fields |
| Diving | Surface to ocean floor | Bathymetry, light attenuation, underwater visibility |
| Submarine | Down to ~11 km | Full-depth exploration of trenches |
| Free camera / orbit | Up to space | Seamless transition from street level to the whole globe |

## Layered Architecture

The planet is built as independent, stackable layers. Each layer has its own data source, its own tile pyramid and its own level of detail, and can be toggled, updated or replaced without touching the others.

| # | Layer | What it provides | Main public sources |
|---|---|---|---|
| 0 | Geodesy | Ellipsoid, coordinate systems (geodetic, ECEF, ENU), precision handling | WGS84, EGM2008 geoid |
| 1 | Terrain | Land elevation | Copernicus DEM GLO-30, NASADEM / SRTM, ALOS AW3D30 |
| 2 | Bathymetry | Ocean and lake floor | GEBCO, NOAA ETOPO 2022, EMODnet |
| 3 | Imagery | Surface color and textures | Sentinel-2, Landsat 8/9, NASA Blue Marble, NAIP (US) |
| 4 | Land cover and materials | What the ground is made of (rock, sand, grass, snow, urban) to drive procedural detail | ESA WorldCover 10 m, Copernicus Land Cover |
| 5 | Hydrology | Rivers, lakes, coastlines | HydroSHEDS, OpenStreetMap water |
| 6 | Vegetation | Forests, canopy height, species distribution | Global canopy height maps (ETH, Meta/WRI), WorldCover |
| 7 | Buildings and infrastructure | Buildings, roads, rails, bridges, ports, airports | OpenStreetMap, Overture Maps, Microsoft and Google open building footprints |
| 8 | Ocean | Waves, currents, sea surface temperature | NOAA WaveWatch III, Copernicus Marine Service |
| 9 | Atmosphere and weather | Sky, clouds, wind, precipitation, fog | NOAA GFS, ECMWF Open Data, ERA5, GOES / Himawari imagery |
| 10 | Night and sky | City lights, sun, moon and stars | NASA Black Marble (VIIRS), JPL ephemerides, Hipparcos / Gaia |

Higher layers depend on lower ones (buildings sit on terrain, waves sit on bathymetry-aware water), never the other way around.

## View-Driven Streaming

Loading the entire planet is impossible, so the system only loads what the user can see, at the detail they can perceive.

1. **Hierarchical tiles.** Every layer is split into a quadtree of tiles over the globe. Coarse tiles cover continents, fine tiles cover a few meters.
2. **Screen-space error.** A tile is refined only when its geometric error, projected on screen, exceeds a pixel threshold. Distant areas stay coarse, nearby areas get full detail.
3. **Culling.** Tiles outside the view frustum or below the horizon are never requested.
4. **Preview first, refine later.** A low-resolution version of each area appears immediately and is progressively replaced by higher-resolution data, so the user never sees an empty world.
5. **Predictive prefetch.** The camera's speed, heading and transport mode are used to request tiles ahead of the user (a jet needs a wide, coarse look-ahead; a diver needs a narrow, detailed one).
6. **Multi-level cache.** GPU memory, RAM (LRU), local persistent storage and CDN.

### Formats under consideration

| Purpose | Format |
|---|---|
| 3D tile streaming | OGC 3D Tiles 1.1 (implicit tiling) |
| Terrain meshes | quantized-mesh, glTF |
| Rasters (elevation, imagery) | Cloud Optimized GeoTIFF (COG), PMTiles |
| GPU textures | KTX2 / Basis Universal |
| Mesh compression | Draco, meshoptimizer |

## Planet-Scale Precision

A 32-bit float cannot place an object with centimeter accuracy at 6,000 km from the origin. The engine handles this with:

- 64-bit coordinates on the CPU for all world positions.
- Camera-relative (floating origin) rendering on the GPU.
- Logarithmic or reversed depth buffer to render from 10 cm to 40,000 km in the same frame.

## Realism Pipeline

- Physically based materials driven by land cover classes.
- Procedural detail textures blended over satellite imagery for close-up views, where satellite resolution runs out.
- Precomputed atmospheric scattering (Rayleigh and Mie) for a correct sky at any altitude and time of day.
- Volumetric clouds seeded from real cloud cover and weather model data.
- FFT-based ocean surface driven by wave data, with foam, refraction and caustics.
- Real sun and moon positions for any date and time.

## MCP Integration (planned)

The planet will expose a Model Context Protocol (MCP) server so AI agents and tools can interact with it:

- Query any coordinate: elevation, depth, land cover, current weather, wind.
- Move the camera or a vehicle to a place or along a route.
- Trigger data ingestion and refresh of specific layers.

## Data Licensing and Attribution

Each dataset has its own license. Some require attribution, some require share-alike (OpenStreetMap, ODbL) and some restrict commercial use (certain cloud-free satellite mosaics). Every layer will declare its sources, and the application will display the required attributions for the data on screen.

## Roadmap

| Phase | Goal |
|---|---|
| 1 | Globe: real ellipsoid inside the solar system, land and ocean floor relief, geographic coordinates, zoom and free camera |
| 2 | Physics and character: collisions, gravity, walking and follow camera |
| 3 | First geographic region: a walkable pilot area in the Recife metropolitan region, with real streets and buildings |
| 4 | Local streaming: continuous travel between cells, with predictive loading, cache and level of detail |
| 5 | City enrichment: generated buildings replaced by our own models, keeping their geographic identity |
| 6 | Planetary scale and gameplay: streets, buildings and vegetation worldwide, satellite imagery, water surface, diving and boats, atmosphere, day/night cycle, sun and moon, ground vehicles and aircraft with physics, live weather, wind and clouds, traffic and characters, MCP server |

This order prevails over the one in section 9 of the [vision document](./docs/world-engine-technical-vision.md) (in Portuguese).

## Tech Stack

Candidate stack, not final. Each choice will be confirmed by performance, compatibility and license tests.

| Area | Candidate |
|---|---|
| Main language | Rust (Python only where geospatial libraries justify it) |
| Graphics | wgpu, with Vulkan when needed |
| Entities | Bevy ECS or our own |
| Physics | Rapier 3D |
| Parallelism and I/O | Rayon, Tokio |
| Geospatial processing | GDAL, PROJ |
| Geographic database | PostgreSQL + PostGIS |
| 3D models | glTF / GLB, Blender |
| Object storage | S3 compatible or MinIO |

Full list and reasoning in section 5 of the [vision document](./docs/world-engine-technical-vision.md) (in Portuguese).

## Contributing

Ideas about data sources, rendering techniques and architecture are welcome through issues.

## License

To be defined.
