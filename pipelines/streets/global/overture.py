import numpy as np
import pyarrow.fs as fs
import pyarrow.parquet as pq

RELEASE = "2026-12-16.0"
ROOT = f"overturemaps-us-west-2/release/{RELEASE}/"
SEGMENTS = "theme=transportation/type=segment"
INFRASTRUCTURE = "theme=base/type=infrastructure"
LINE_HEADER_BYTES = 9
POINT_BYTES = 16


def storage():
    return fs.S3FileSystem(anonymous=True, region="us-west-2", request_timeout=60, connect_timeout=30)


def part_paths(s3, dataset):
    found = s3.get_file_info(fs.FileSelector(ROOT + dataset))
    return sorted(entry.path for entry in found if entry.is_file)


def read_group(s3, path, metadata, group, columns):
    for attempt in range(4):
        try:
            source = pq.ParquetFile(path, filesystem=s3, metadata=metadata, pre_buffer=True)
            return source.read_row_group(group, columns=columns, use_threads=False)
        except OSError:
            if attempt == 3:
                raise


def line_coordinates(column):
    array = column.combine_chunks()
    buffers = array.buffers()
    offsets = np.frombuffer(buffers[1], np.int32, len(array) + 1, array.offset * 4)
    data = np.frombuffer(buffers[2], np.uint8)[offsets[0]:offsets[-1]]
    offsets = offsets.astype(np.int64) - offsets[0]
    starts = offsets[:-1]
    if len(array) and not (np.all(data[starts] == 1) and np.all(data[starts + 1] == 2)):
        raise ValueError("geometry is not a little endian linestring")
    keep = np.ones(len(data), bool)
    keep[(starts[:, None] + np.arange(LINE_HEADER_BYTES)).ravel()] = False
    points = np.frombuffer(data[keep].tobytes(), "<f8").reshape(-1, 2)
    counts = (np.diff(offsets) - LINE_HEADER_BYTES) // POINT_BYTES
    return points, counts
