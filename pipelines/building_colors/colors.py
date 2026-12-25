import numpy

EXPOSURE = 2.0
LINEAR_TO_XYZ = numpy.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
WHITE = numpy.array([0.9505, 1.0, 1.089])


def displayed(reflectance: numpy.ndarray) -> numpy.ndarray:
    return numpy.clip(reflectance * EXPOSURE, 0, 1)


def to_lab(reflectance: numpy.ndarray) -> numpy.ndarray:
    ratio = displayed(reflectance) @ LINEAR_TO_XYZ.T / WHITE
    curve = numpy.where(ratio > 0.008856, numpy.cbrt(ratio), 7.787 * ratio + 16 / 116)
    lightness = 116 * curve[..., 1] - 16
    return numpy.stack([lightness, 500 * (curve[..., 0] - curve[..., 1]), 200 * (curve[..., 1] - curve[..., 2])], -1)


def to_hex(reflectance: numpy.ndarray) -> list[str]:
    linear = displayed(reflectance)
    encoded = numpy.where(linear <= 0.0031308, linear * 12.92, 1.055 * linear ** (1 / 2.4) - 0.055)
    return ["#" + bytes(row).hex().upper() for row in numpy.round(encoded * 255).astype(numpy.uint8).tolist()]
