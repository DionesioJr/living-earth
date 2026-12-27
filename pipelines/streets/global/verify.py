import argparse
import math
import os
import struct
import zlib

import codec
import roads

PLACES = [
    ("América do Sul", "São Paulo, Av. Paulista", -23.5614, -46.6559, "Paulista"),
    ("América do Sul", "Manaus", -3.1190, -60.0217, None),
    ("América do Sul", "Brasília, Eixo Monumental (N1)", -15.7934, -47.8823, "N1"),
    ("América do Sul", "Buenos Aires, 9 de Julio", -34.6037, -58.3816, "9 de Julio"),
    ("América do Sul", "Santiago", -33.4420, -70.6540, "Libertador"),
    ("América do Sul", "Lima", -12.0464, -77.0428, None),
    ("América do Sul", "Bogotá", 4.6097, -74.0817, None),
    ("América do Sul", "Caracas", 10.5000, -66.9167, None),
    ("América do Sul", "La Paz", -16.4957, -68.1335, None),
    ("América do Sul", "Ushuaia", -54.8070, -68.3070, None),
    ("América do Norte", "Nova York, Broadway", 40.7580, -73.9855, "Broadway"),
    ("América do Norte", "Los Angeles", 34.0522, -118.2437, None),
    ("América do Norte", "Chicago", 41.8827, -87.6233, "Michigan"),
    ("América do Norte", "Toronto", 43.6532, -79.3832, "Queen"),
    ("América do Norte", "Cidade do México", 19.4326, -99.1332, None),
    ("América do Norte", "Anchorage", 61.2176, -149.8997, None),
    ("América do Norte", "Havana", 23.1360, -82.3590, None),
    ("América do Norte", "Cidade do Panamá", 8.9824, -79.5199, None),
    ("América do Norte", "Vancouver", 49.2827, -123.1207, None),
    ("Europa", "Paris, Champs-Élysées", 48.8698, 2.3078, "Champs"),
    ("Europa", "Londres, Oxford Street", 51.5154, -0.1410, "Oxford"),
    ("Europa", "Lisboa", 38.7223, -9.1393, None),
    ("Europa", "Madri, Gran Vía", 40.4200, -3.7058, "Gran V"),
    ("Europa", "Roma", 41.8992, 12.4731, "Corso"),
    ("Europa", "Berlim", 52.5170, 13.3889, "Linden"),
    ("Europa", "Moscou", 55.7558, 37.6173, None),
    ("Europa", "Istambul", 41.0369, 28.9850, None),
    ("Europa", "Atenas", 37.9755, 23.7348, None),
    ("Europa", "Reykjavík", 64.1466, -21.9426, None),
    ("Europa", "Tromsø", 69.6492, 18.9553, None),
    ("Europa", "Kiev", 50.4501, 30.5234, None),
    ("África", "Cairo", 30.0444, 31.2357, None),
    ("África", "Lagos", 6.4550, 3.3941, None),
    ("África", "Nairóbi", -1.2864, 36.8172, None),
    ("África", "Cidade do Cabo", -33.9249, 18.4241, None),
    ("África", "Joanesburgo", -26.2041, 28.0473, None),
    ("África", "Luanda", -8.8147, 13.2302, None),
    ("África", "Maputo", -25.9653, 32.5892, None),
    ("África", "Dacar", 14.6937, -17.4441, None),
    ("África", "Adis Abeba", 9.0108, 38.7613, None),
    ("África", "Kinshasa", -4.3217, 15.3125, None),
    ("África", "Marrakech", 31.6258, -7.9891, None),
    ("África", "Antananarivo", -18.9100, 47.5250, None),
    ("África", "Tombuctu", 16.7735, -3.0074, None),
    ("Ásia", "Tóquio, Ginza", 35.6717, 139.7650, None),
    ("Ásia", "Pequim", 39.9075, 116.3974, None),
    ("Ásia", "Xangai", 31.2304, 121.4737, None),
    ("Ásia", "Seul", 37.5665, 126.9780, None),
    ("Ásia", "Déli", 28.6315, 77.2167, None),
    ("Ásia", "Mumbai", 18.9430, 72.8238, "Marine"),
    ("Ásia", "Bangcoc", 13.7460, 100.5340, None),
    ("Ásia", "Jacarta", -6.1950, 106.8230, None),
    ("Ásia", "Manila", 14.5995, 120.9842, None),
    ("Ásia", "Dubai", 25.1972, 55.2744, None),
    ("Ásia", "Teerã", 35.6892, 51.3890, None),
    ("Ásia", "Ulan Bator", 47.9184, 106.9177, None),
    ("Ásia", "Catmandu", 27.7172, 85.3240, None),
    ("Ásia", "Novosibirsk", 55.0302, 82.9204, None),
    ("Oceania", "Sydney, George Street", -33.8700, 151.2070, "George"),
    ("Oceania", "Melbourne", -37.8136, 144.9631, None),
    ("Oceania", "Perth", -31.9523, 115.8613, None),
    ("Oceania", "Alice Springs", -23.6980, 133.8807, None),
    ("Oceania", "Auckland", -36.8485, 174.7633, None),
    ("Oceania", "Port Moresby", -9.4780, 147.1500, None),
    ("Oceania", "Suva", -18.1416, 178.4419, None),
    ("Oceania", "Papeete", -17.5390, -149.5660, None),
]

REACH_CELLS = 1


def cell_payload(folder, group, column, row, file_level, cell_level):
    x, y, cell = roads.file_of(column, row, file_level, cell_level)
    path = os.path.join(folder, group, str(x), f"{y}.bin")
    if not os.path.exists(path):
        return b""
    with open(path, "rb") as source:
        head = source.read(6)
        if head[:4] != codec.MAGIC:
            source.seek(0)
            return b"".join(codec.read_records(source.read()).get(cell, []))
        index = source.read(codec.ENTRY.size * struct.unpack("<H", head[4:])[0])
        for found, offset, length in codec.ENTRY.iter_unpack(index):
            if found == cell:
                source.seek(offset)
                return zlib.decompress(source.read(length))
    return b""


def number(data, at):
    value = shift = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            return value, at


def road_names(data):
    at = 0
    while at < len(data):
        order, length = data[at], data[at + 2]
        name = data[at + 3:at + 3 + length].decode(errors="replace")
        count, at = number(data, at + 3 + length)
        for _ in range(2 * count):
            _, at = number(data, at)
        yield order, name


def neighbourhood(latitude, longitude, level):
    size = 180.0 / (1 << level)
    column = int((longitude + 180.0) / size)
    row = int((90.0 - latitude) / size)
    for east in range(-REACH_CELLS, REACH_CELLS + 1):
        for south in range(-REACH_CELLS, REACH_CELLS + 1):
            yield (column + east) % (2 << level), row + south


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("folder")
    folder = arguments.parse_args().folder
    missing = 0
    for continent, place, latitude, longitude, wanted in PLACES:
        found = []
        furniture = 0
        for column, row in neighbourhood(latitude, longitude, roads.NEAR_CELL_LEVEL):
            for group in ("near", "local"):
                data = cell_payload(folder, group, column, row, roads.NEAR_FILE_LEVEL, roads.NEAR_CELL_LEVEL)
                found.extend(road_names(data))
            data = cell_payload(folder, "furniture", column, row, roads.NEAR_FILE_LEVEL, roads.NEAR_CELL_LEVEL)
            at = 0
            while at < len(data):
                furniture += data[at] == 0
                _, at = number(data, at + 1)
                _, at = number(data, at)
        names = {name for _, name in found if name}
        majors = sum(order < 5 for order, _ in found)
        lines = sum(
            bool(cell_payload(folder, "mid", column, row, 4, 8))
            for column, row in neighbourhood(latitude, longitude, 8)
        )
        is_named = wanted is None or any(wanted.lower() in name.lower() for name in names)
        present = bool(found) and lines > 0 and is_named
        missing += not present
        status = "OK   " if present else "FALTA"
        note = "" if is_named else f" (sem o nome '{wanted}')"
        print(f"{status} {continent:17} {place:28} ruas {len(found):5} principais {majors:4} nomes {len(names):4} semáforos {furniture:3}{note}")
    print(f"{len(PLACES) - missing} de {len(PLACES)} lugares presentes")


if __name__ == "__main__":
    main()
