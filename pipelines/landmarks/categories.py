import re

from names import normalize

LANDMARK_CATEGORIES = {
    "museum", "monument", "cultural_center", "theatre_venue", "stadium_arena", "zoo", "aquarium",
    "religious_landmark", "planetarium", "science_attraction", "historic_site", "art_gallery", "music_venue",
}
NAMED_ONLY_CATEGORIES = {"historic_site", "art_gallery", "music_venue"}
HOSPITAL_CATEGORIES = {"hospital", "emergency_department", "emergency_or_urgent_care_facility"}
SCHOOL_CATEGORIES = {
    "elementary_school", "middle_school", "high_school", "preschool", "college_university", "place_of_learning",
}
SQUARE_CATEGORIES = {"public_plaza", "park", "garden", "historic_site"}
CHURCH_CATEGORIES = {
    "christian_place_of_worship", "place_of_worship", "jewish_place_of_worship", "buddhist_place_of_worship",
    "muslim_place_of_worship",
}
FOOD_CATEGORIES = {
    "restaurant", "casual_eatery", "fast_food_restaurant", "cafe", "coffee_shop", "bar", "food_court",
}
SHOP_CATEGORIES = {
    "shopping", "superstore", "department_store", "pharmacy_and_drug_store", "market", "farmers_market",
}
HOTEL_CATEGORIES = {"hotel", "resort", "inn"}

LANDMARK_NAME = re.compile(
    r"^(museu|memorial|monumento|marco|forte|fortim|torre|farol|teatro|cine teatro|paco|sinagoga|casa da cultura|"
    r"mercado de|estadio|arena|oficina brennand|instituto ricardo brennand|embaixada dos bonecos|ruinas|observatorio)\b"
    r"|^praca do marco zero$"
)
CULTURAL_NAME = re.compile(
    r"\b(museu|memorial|monumento|cultural|cultura|teatro|cinema|cine|instituto|fundacao|galeria|estadio|arena|"
    r"auditorio|forte|torre|farol|paco|mercado|oficina|arquivo|biblioteca|observatorio|planetario|zoologico|"
    r"aquario|santuario|sinagoga|engenho|mamam|memorias|espaco ciencia|ginasio|conservatorio|bale|embaixada)\b"
)
BUSINESS_NAME = re.compile(r"\b(store|loja|bar|restaurante)\b")
HOSPITAL_NAME = re.compile(r"\b(hospital|maternidade|policlinica|upa|pronto socorro)\b")
NOT_A_HOSPITAL = re.compile(r"\b(veterinari\w+|fisioterapia|odonto\w*|pet|capela|escola|estacionamento|farmacia)\b")
SCHOOL_NAME = re.compile(
    r"\b(escola|colegio|creche|faculdade|universidade|instituto|centro educacional|centro de ensino|educandario|"
    r"educacional|ginasio|erem|etec|senac|senai|sesi|campus|ufpe|ufrpe|unicap|unibra|uninassau|ifpe|upe)\b"
)
SQUARE_NAME = re.compile(r"^(praca|parque|patio|largo|jardim|jardins do baoba)\b")
CHURCH_NAME = re.compile(
    r"\b(igreja|paroquia|capela|matriz|catedral|basilica|santuario|mosteiro|convento|sinagoga|mesquita|templo|"
    r"terreiro|centro espirita|assembleia de deus|salao do reino)\b"
)
INDUSTRIAL_DISTRICT = re.compile(r"\b(distrito|polo|zona|condominio|loteamento|parque|complexo|area) (industrial|empresarial|logistic\w+)\b")
MALL_NAME = re.compile(r"\b(shopping|mall|galeria|center|centro comercial|plaza)\b")
RESIDENCE_NAME = re.compile(r"\b(condominio|condomi nio|residencial|edificio|ed|empresarial|apartamentos?|flat)\b")


def overture_kind(category: str, name: str) -> str | None:
    plain = normalize(name)
    if category in HOTEL_CATEGORIES:
        return "hotel"
    if RESIDENCE_NAME.search(plain):
        return None
    if category in LANDMARK_CATEGORIES or category in SCHOOL_CATEGORIES | SQUARE_CATEGORIES:
        if LANDMARK_NAME.search(plain) and category not in SCHOOL_CATEGORIES and not BUSINESS_NAME.search(plain):
            return "landmark"
    if category in LANDMARK_CATEGORIES and category not in NAMED_ONLY_CATEGORIES | {"monument"}:
        return "landmark" if CULTURAL_NAME.search(plain) else None
    if category in HOSPITAL_CATEGORIES:
        return "hospital" if HOSPITAL_NAME.search(plain) and not NOT_A_HOSPITAL.search(plain) else None
    if category == "shopping_mall":
        return "shopping" if MALL_NAME.search(plain) else None
    if category in SCHOOL_CATEGORIES:
        return "school" if SCHOOL_NAME.search(plain) else None
    if category in SQUARE_CATEGORIES:
        return "square" if SQUARE_NAME.search(plain) else None
    if category in CHURCH_CATEGORIES:
        return "church" if CHURCH_NAME.search(plain) else None
    if category in FOOD_CATEGORIES:
        return "restaurant"
    if category in SHOP_CATEGORIES or category.endswith("_store"):
        return "shop"
    return None


def popular_name(tags: dict[str, str]) -> str:
    portuguese = tags.get("name:pt", "")
    if is_station(tags) and not normalize(tags["name"]).startswith("estacao"):
        return f"Estação {tags['name']}"
    return portuguese if "marco zero" in normalize(portuguese) else tags.get("name", "")


def is_station(tags: dict[str, str]) -> bool:
    return tags.get("railway") in ("station", "halt") and "name" in tags


def is_industrial(tags: dict[str, str]) -> bool:
    return tags.get("landuse") == "industrial" or tags.get("man_made") == "works"


def is_natural_sight(tags: dict[str, str]) -> bool:
    return (tags.get("waterway") in ("waterfall", "dam") or tags.get("natural") in ("waterfall", "peak"))


def openstreetmap_kind(tags: dict[str, str]) -> str | None:
    amenity, tourism, shop = tags.get("amenity"), tags.get("tourism"), tags.get("shop")
    historic, plain = tags.get("historic"), normalize(tags.get("name", ""))
    if shop == "ticket":
        return None
    if is_station(tags) or LANDMARK_NAME.search(normalize(popular_name(tags))):
        return "landmark"
    if is_natural_sight(tags):
        return "landmark"
    if amenity == "hospital":
        return None if NOT_A_HOSPITAL.search(plain) else "hospital"
    if amenity == "place_of_worship":
        return "church"
    if amenity in ("school", "university", "college"):
        return "school"
    if tourism == "hotel":
        return "hotel"
    is_noted = "wikidata" in tags or "wikipedia" in tags
    if tourism in ("attraction", "museum", "viewpoint", "zoo", "aquarium", "theme_park", "gallery"):
        return "square" if SQUARE_NAME.search(plain) else "landmark"
    if historic in ("fort", "castle", "ruins", "monument") or historic and is_noted:
        return "square" if SQUARE_NAME.search(plain) else "landmark"
    if amenity in ("theatre", "arts_centre") or tags.get("leisure") == "stadium" or tags.get("man_made") == "lighthouse":
        return "landmark"
    if amenity == "marketplace":
        return "landmark" if is_noted else "shop"
    if shop == "mall":
        return "shopping"
    if tags.get("leisure") == "park" or tags.get("place") == "square":
        return "square"
    if amenity in ("restaurant", "fast_food", "cafe", "bar", "pub"):
        return "restaurant"
    if amenity == "pharmacy" or shop and shop not in ("vacant", "no"):
        return "shop"
    if is_industrial(tags):
        return None if INDUSTRIAL_DISTRICT.search(plain) else "landmark"
    return "landmark" if tourism == "artwork" and is_noted else None
