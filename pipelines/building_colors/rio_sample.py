# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy>=2", "pillow>=11", "pyproj>=3.7", "rasterio>=1.4", "scipy>=1.14", "shapely>=2.1"]
# ///
import sample

sample.WORKERS = 3
sample.READ_ATTEMPTS, sample.RETRY_SECONDS = 12, 20

if __name__ == "__main__":
    sample.main()
