import re
import unicodedata
from functools import cache

LONGEST_NAME = 44
COMFORTABLE_NAME = 34
SMALL_WORDS = {"a", "as", "o", "os", "e", "de", "da", "das", "do", "dos", "em", "na", "no"}
ACRONYMS = {"upa", "ufpe", "ufrpe", "erem", "etec", "senac", "senai", "sesi", "sesc", "imip", "hope", "ifpe", "upe"}
GENERIC = {
    "hospital", "igreja", "escola", "colegio", "praca", "parque", "restaurante", "lanchonete", "bar", "loja",
    "mercado", "shopping", "museu", "hotel", "pousada", "farmacia", "padaria", "creche", "faculdade", "capela",
    "mercadinho", "cafe", "pizzaria", "home", "casa", "centro", "galeria",
}
GENERIC_WORDS = GENERIC | SMALL_WORDS | {"recife", "olinda", "pe", "pernambuco", "municipal", "estadual"}


@cache
def normalize(text: str) -> str:
    decomposed = unicodedata.normalize("NFKD", text.casefold())
    letters = (c if c.isalnum() else " " for c in decomposed if not unicodedata.combining(c))
    return " ".join("".join(letters).split())


def is_drawable(letter: str) -> bool:
    return letter.isascii() and letter.isprintable() or "\u00c0" <= letter <= "\u017f" or letter in "’ºª°"


def title_word(word: str, position: int) -> str:
    plain = normalize(word)
    if plain in ACRONYMS:
        return word.upper()
    if position and plain in SMALL_WORDS:
        return word.lower()
    return word[:1].upper() + word[1:].lower()


def clean_name(raw: str) -> str | None:
    text = unicodedata.normalize("NFKC", raw).replace("\u2014", "-").replace("\u2013", "-")
    text = "".join(letter if is_drawable(letter) else " " for letter in text)
    text = re.split(r"\s*[|•\[]\s*|\s*//\s*", text)[0]
    if len(text) > COMFORTABLE_NAME:
        text = re.split(r"\s+-\s*|\s*-\s+|\s*[,:(]\s*", text)[0]
    text = " ".join(text.split()).strip(" -.,;:/*_\"'!")
    text = re.sub(r"^\d{4}\s+", "", text)
    letters = [c for c in text if c.isalpha()]
    if len(letters) < 3 or len(text) > LONGEST_NAME or re.search(r"\d{5,}|www\.|\.com|@|#", text):
        return None
    if all(c.isupper() for c in letters) and len(text) > 6 or all(c.islower() for c in letters):
        text = " ".join(title_word(word, position) for position, word in enumerate(text.split()))
    if normalize(text) in GENERIC:
        return None
    return text[0].upper() + text[1:]


@cache
def distinctive_words(name: str) -> frozenset[str]:
    words = normalize(name).split()
    return frozenset(word for word in words if word not in GENERIC_WORDS) or frozenset(words)


def is_same_name(first: str, second: str) -> bool:
    one, other = normalize(first), normalize(second)
    if one == other or one.replace(" ", "") == other.replace(" ", ""):
        return True
    left, right = distinctive_words(first), distinctive_words(second)
    return left <= right or right <= left
