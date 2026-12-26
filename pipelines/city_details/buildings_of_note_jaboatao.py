from facade_descriptions import floor, style

ATTRIBUTION = (
    "Fábrica da Vitarella (Jaboatão): cores de parede a partir da foto \"Vitarella - panoramio\", de "
    "Rodrigo Pereira da S… (CC BY-SA 3.0, Wikimedia Commons). Alturas estimadas com Google Open Buildings "
    "2.5D Temporal (CC BY 4.0) e Copernicus DEM GLO-30. Cores de telhado: CBERS-4A/WPM, INPE (CC BY 4.0). "
    "Contornos e nomes: © colaboradores do OpenStreetMap (ODbL) e Overture Maps Foundation"
)

PHOTOS = ["Vitarella - panoramio.jpg"]

CLADDING = dict(wall="#e2cc9a", trim="#cdb585", frame="#6f7376", plinth="#c2a08a", rail="#8d8d8a")
WHITE = dict(wall="#e9e8e2", trim="#d2d1ca", frame="#6f7376", plinth="#c9c5bb", rail="#8d8d8a")
FRONT = dict(wall="#e8e1cc", trim="#f4f1e6", frame="#4d5a66", plinth="#c2a08a", rail="#8d8d8a")
SERVICE = dict(wall="#dccdae", trim="#efe8d6", frame="#585c60", plinth="#a98f7c", rail="#8d8d8a")
PLAIN = dict(wall="#d5c3a6", trim="#d5c3a6", frame="#6f7376", plinth="#b39a86", rail="#8d8d8a")

DOCKS = "vit_docks"
DOCK_SPREAD = 60
DOCK_BEARINGS = {
    "936f8bc1": (225,),
    "44c7983e": (135, 315),
    "1da00260": (315,),
    "8c6ad785": (315,),
}
CANOPY_DEPTH_M = 0.5


def styles() -> dict:
    strip = floor(2.0, "ribbon", "glass", 1.0, 0.4, 1.5)
    return {
        "vit_hall": style(CLADDING, 1.6, [floor(4.0), floor(7.0), strip], cornices=False, parapet_m=0.6,
                          plinth_m=3.6, pilasters=True),
        "vit_white": style(WHITE, 1.8, [floor(4.0), floor(6.0), strip], cornices=False, parapet_m=0.6,
                           plinth_m=1.2, pilasters=True),
        DOCKS: style(CLADDING, 5.0, [floor(5.4, "rect", "shutter", 3.2, 1.2, 4.6), floor(5.6), strip],
                     cornices=False, parapet_m=0.6, plinth_m=1.2),
        "vit_front": style(FRONT, 3.2, [
            floor(4.0, "ribbon", "glass", 1.0, 0.4, 3.2),
            floor(4.0, "ribbon", "glass", 1.0, 1.0, 2.8),
            floor(3.0),
        ], parapet_m=0.8, plinth_m=0.4),
        "vit_service": style(SERVICE, 4.0, [floor(5.0, "rect", "glass", 1.4, 1.2, 2.8)], cornices=False,
                             parapet_m=0.3, plinth_m=0.5),
        "vit_plain": style(PLAIN, 6.0, [floor(4.0)], cornices=False),
    }


def buildings() -> dict:
    entries = {}
    for line in OUTLINES.split("\n"):
        identifier, kind, height, roof = line.split()
        name, _, is_canopy = kind.partition("+")
        entry = {"style": f"vit_{name}", "height_m": float(height), "roof": f"#{roof.lower()}"}
        if is_canopy:
            entry["from_m"] = round(float(height) - CANOPY_DEPTH_M, 2)
        if bearings := DOCK_BEARINGS.get(identifier[:8]):
            entry["fronts"] = [{"toward": toward, "spread": DOCK_SPREAD, "style": DOCKS} for toward in bearings]
        entries[identifier] = entry
    return entries


OUTLINES = """\
01ee764b-a735-4dcd-a020-9ae40baf57d0 plain+canopy 3 C9C6BF
0447457a-3cf8-4903-a4bd-8f6b27aa3063 service 8.5 7F7C77
059cddd4-762b-4098-b687-2d3d8d76a558 front 13 FEFEFE
05f157ca-a390-4037-b63b-e34b559ce02a plain+canopy 3 3E5C99
07a1760f-bf87-4e6c-b0fb-10f53cd35cc8 plain+canopy 3 3E5C99
090cdc49-98f2-466c-b68a-dbc7ff53359d front 3 B4B0A7
0938f3b6-1d41-47aa-84d9-9ad9a85b131b plain 6.5 B4B0A7
0941d7c1-384f-4b2b-be45-75465ae146eb service 3 B4B0A7
0be17bb1-e447-47ad-b99e-b989c40e77cc plain+canopy 3 C9C6BF
0c87373d-a082-4384-9321-237ddea1126f plain 3.5 B4B0A7
0cae1872-2f2f-47b2-94e8-0eff79f35bbd plain 3.5 B4B0A7
0d4c6d0a-b6f3-47dd-84b6-577ffffd3818 service 8 A3A3A0
0d86b313-c836-44af-93eb-6bdd8b7a5fc1 service 3 B4B0A7
129899b3-5de1-45bc-ae81-7513bf0b75ce plain+canopy 3 3E5C99
145c8c8a-13e7-4afb-8920-001f1035d7e3 plain 7 B4B0A7
16415733-2193-44ac-9331-9178600478c3 plain+canopy 3 C9C6BF
1889059b-8632-481f-8e41-f743ea259006 plain+canopy 3 3E5C99
1a402d40-0027-4acf-ac01-b1b1f4afdf2f plain 6 B4B0A7
1ac80455-3453-4d5b-b418-9c6def6721d2 plain+canopy 3 C9C6BF
1cb30ebe-abdd-4b6f-b49b-3adb89a2f6fe service 3.5 B4B0A7
1d20fd86-4d02-4108-a0a2-0fbd778b38a3 plain+canopy 3 C9C6BF
1da00260-9b80-43dc-9782-0f898907c7bd white 12 F8F8F8
1f0a4cee-b6f1-40bc-b3b6-da49cc745762 plain+canopy 3 3E5C99
201e42c2-60ba-4cdd-a28d-ad1d89845ae9 plain+canopy 3 3E5C99
211bfff4-39d3-457f-82db-381b5ddb8d81 front 5 D0CCBB
21de35c4-0326-4c9c-8c15-6d9df5513e77 plain+canopy 3 C9C6BF
232d8227-21a2-4eb1-8c02-52da720ee9ae service 3.5 B4B0A7
2b7d4068-925a-4ecb-a74c-a8bf810233d1 plain+canopy 3 C9C6BF
2c23f0a3-608e-475a-bda7-1cf23b366dcc plain 10 B4B0A7
2ddb9f3c-1718-4f21-a70a-fe4dbe4bc954 plain 4.5 B4B0A7
2dfb2cb6-aa94-456a-8ecc-f717b958a5e0 plain+canopy 7.5 C3BDB5
2f804a37-c6b4-43a2-a71e-09ff22feed59 service 3 B4B0A7
2f9bfcc0-2141-4b0d-a569-3a56248acdbe front 6 BFBBB3
3337e04e-c6c4-4bbb-8375-229abe6035aa plain+canopy 3 3E5C99
346f1218-cc62-47cf-b108-409e2b6dd253 plain 3.5 B4B0A7
3653e0ff-a152-4b99-809b-7e4182f8ba31 plain 3.5 B4B0A7
36c37b79-a1ad-4d18-b34b-ad2916ea12f8 service 4.5 B4B0A7
3722d96b-053d-457b-96f3-cba49e3d49a9 service 3.5 B4B0A7
3776a690-10cc-4956-b7e7-8a0dc3c407f2 service 5 B4B0A7
39e1cc28-0d26-4519-ad81-639bb00877a4 plain+canopy 3 C9C6BF
3cf22c36-4619-4662-8346-94afdb2b408f front 11.5 D1CABE
3e09ec2d-ce44-4bc8-afdf-091d50b9c215 plain+canopy 3 3E5C99
3e26502d-172b-4236-9b55-4e1e64f499bb plain+canopy 3 3E5C99
3f6dfa0c-f39d-4712-9e00-880c1b0e53d8 service 7.5 AFA89E
3f72c2b5-8a43-4a5a-9bf2-c4c4255ab165 service 4.5 B4B0A7
41a8e2d8-9647-43ef-bdc1-465e3c2e7d88 service 4 B4B0A7
41ca74dd-5e8f-4cb0-8766-dfeac1806c8c plain 3.5 B4B0A7
42c24d90-7c91-436d-adc1-2bda8d4b7262 service 5 B4B4A9
43fc61fc-fefb-420f-bb80-04ad911efd58 plain 8.5 B4B0A7
446ad5c8-fb33-4657-a242-0129c7d51590 service 14.5 B4B0A7
44c7983e-5c3c-49b7-9ad9-532d8849579d hall 14 B0ADA6
44cd0d50-b64c-4715-880f-d4ed697fe424 plain 6.5 B4B0A7
48ba6188-c264-4649-9eed-47a151c3960e plain 3.5 B4B0A7
497deab2-a87d-4af0-a917-b2107c54d37e plain+canopy 3 C9C6BF
4a0d934a-64c6-4b78-8665-85cb1ea3fa7a plain+canopy 3 3E5C99
4b88b5fa-7958-473b-901b-a5bc142a7db8 front 11 C6BEB5
4ca7af05-d0ea-4308-a190-e7e6edfc7679 service 6 868080
4e73b97d-daf0-479d-84bb-318a0a1d87e7 service 6.5 B4B0A7
4ebdec5d-a9b8-49f2-8e28-c8fcc184183c plain+canopy 3 C9C6BF
4f50c748-df70-49ed-9ea3-dc9d0c223869 service 3 B4B0A7
526000d6-9641-4e0c-b57e-7927d5478620 white 13 E5EAD5
53a30be5-8b19-4dd1-b9fc-b976c591c48d plain+canopy 3 3E5C99
54e6eb9a-67da-4fe5-8dfe-54a7cf8aaf60 plain+canopy 3 3E5C99
5514a3ad-fb16-4311-a274-88df21a9c634 plain+canopy 3 C9C6BF
569c80f1-8b0c-4f69-8373-0a270e1d13e2 plain+canopy 3 C9C6BF
56f96ecb-9b86-453c-ba2a-5301e0e837ef plain+canopy 3 C9C6BF
5ae0a4f3-a573-4fd8-88a7-d346b8178729 plain+canopy 3 3E5C99
5b3a797b-10a0-47d2-ba31-21771997e80c plain 3 B4B0A7
5b43696d-a41f-4448-a3c8-8c3a4ab91261 service 3.5 B4B0A7
61364c44-0cae-447c-bef0-046980d379eb service 3.5 B4B0A7
617e66e8-e908-4de5-954c-9d537148e257 plain 3.5 B4B0A7
62d5ca51-49c2-49ce-a3dc-09e2a0c0a97d plain+canopy 3 3E5C99
645dd67e-4bb6-4bcb-bbad-f3626722e42d service 3.5 B4B0A7
655961bd-3a87-41f9-b39d-73ed9bf0121c white 7.5 C5C0B6
65edbc61-c997-4eb3-9c44-49019ea3a1d6 service 3.5 B4B0A7
69f1b17f-40dd-4792-981a-b634de0ef0f1 plain 8.5 B4B0A7
6adce857-c50b-4392-97af-e6f868d9d644 plain+canopy 3 3E5C99
6c4b9599-7b6d-4b7f-84eb-fd912cdc2311 plain 3.5 B4B0A7
6df69516-a7a3-4540-b81b-c37a5c57b99f plain 4 B4B0A7
6ed6a068-65f9-481c-87de-ac4738e432b7 service 3.5 B4B0A7
7176fc15-be53-4d6f-9813-dcba8342ba1a service 5.5 A9A69C
726b9960-733f-4c1d-ae39-a7bcf9fe5c10 service 6.5 908E89
7377032a-10bd-4aac-939d-9fe40c613d13 plain+canopy 3 C9C6BF
73e2d58c-cc93-46a6-a494-56fe3c7e9fae plain+canopy 3 C9C6BF
75010f83-bcf5-4995-bf9f-8c22cf8a8571 plain+canopy 3 C9C6BF
75577e57-a193-4afe-b161-e8fa808f835d plain 7.5 B4B0A7
76a2aa5d-a0e2-4332-9ba7-71036a11ce12 plain+canopy 3 C9C6BF
76f774d4-b928-41bd-80bd-8fa3f79087fc plain+canopy 3 C9C6BF
77d87d49-eb63-4152-8539-1de9934e5ac8 service 3 B4B0A7
786c9977-36cd-40b7-9a65-86bb4520a9b7 plain 10 B4B0A7
7969a325-7a8a-49ca-bc3e-da07cb181316 service 5 A8A6A0
797e2f2b-6591-4c72-b48f-3da08c530efa plain 3.5 B4B0A7
7e6f1ca0-a14b-4316-9153-aca8cb34322e plain+canopy 3 C9C6BF
7f6bda51-78a4-4ae7-a60f-85213e4dc37b plain 3.5 B4B0A7
833ebfdd-b9ab-4bd8-b241-bbe7abc43e1e plain+canopy 9.5 9B9894
836d16db-7200-4313-8247-9bddcf1fdd6b service 4.5 B4B0A7
8620c37c-0598-476c-b445-2effb9dbb1a4 plain 3.5 B4B0A7
8915fd43-54a0-4a4b-8300-037db03f8ae5 plain 3.5 B4B0A7
8944c99d-d67c-40f5-8b5a-d6ee16a7f055 service 3.5 B4B0A7
8b6fcc61-bfc7-449b-b1ea-1ab1e1e1f580 plain+canopy 3 3E5C99
8c6ad785-aeb6-4e55-9add-17e548e11e52 hall 13 8F8B86
8e04b71e-a6d9-4489-9aa7-d98775f3519d white 6 E9ECDB
8e333587-a47a-443c-8ebf-2c65bd1ca5f3 service 7 F4F4F4
8ea37a76-2882-4b4f-9989-3fa98eb6668c service 7.5 817A7B
8f1e6fba-5b06-466c-895a-55ff2c51347e plain+canopy 3 3E5C99
90892a3b-7c1e-43c3-b452-32db05298692 plain+canopy 3 C9C6BF
90d7c87c-e89a-4541-a59a-09d5c3db54b9 plain 3.5 B4B0A7
9308da5c-a604-40f3-8b44-6266254d60dc plain 7.5 B4B0A7
936f8bc1-6baf-4a49-841f-236ccd816e6f hall 16 9B9893
9488bbd1-aab4-4245-90ec-bdc59c8bfb35 plain+canopy 3 C9C6BF
959d100d-500b-4e52-88f5-6953c19b87a8 plain 3 B4B0A7
962e912f-bef1-4eef-a503-4e125cb71332 plain+canopy 4.5 B4B0A7
9681377e-6d96-4c4f-8c2b-fbf16e1f0f1d plain+canopy 3 C9C6BF
97aeaa74-ec5f-4b93-ad07-6d3665bf057e plain+canopy 3 3E5C99
9868362a-c285-44f4-84d9-942a3da82fbb plain+canopy 3 3E5C99
98bcdfb2-7dec-4c60-ad50-e4827de7ad3e plain 3.5 B4B0A7
9a2cf778-1ff2-4fd6-b75a-5d59785caa53 plain 3.5 B4B0A7
9e36878e-6cd7-4ec8-ae84-0c5260685b6c plain+canopy 7 AAA7A0
9e98a00e-5dd1-4932-87ea-845b774e0d48 service 8.5 BBB5A9
a06ce091-a312-40e7-b8cd-3bf185988823 plain+canopy 3 3E5C99
a1803585-47ce-464b-aa2c-656a812b8b86 plain+canopy 3 C9C6BF
a4902631-00cd-4673-a20a-30578e6ed3e1 plain 3.5 B4B0A7
a4e4f31b-c7cf-4164-bde2-65d0e27fd92a plain 3.5 B4B0A7
a6bd6ac2-867e-4a8c-82c8-32647dc876f8 service 3.5 B4B0A7
abf3a316-4d2d-4870-a2fd-0223ee08aedc plain 12 B4B0A7
ace0262f-903e-418b-9aaa-46d1f14fa67a plain+canopy 3 3E5C99
ad76cc8c-7517-4ca7-a5f4-f7bf24b2b569 plain 3.5 B4B0A7
ade17668-912c-4e12-868b-5be56c4006f5 service 9 B6ABA3
ae506590-aaf5-4f75-a53d-bb5f5d2cee75 plain+canopy 3 C9C6BF
ae9dac64-c9ad-4702-9639-14b3fb3197fe service 3.5 B4B0A7
aed407fc-3ee5-4b62-92bb-e3896eed1ef6 plain 3.5 B4B0A7
b04e1faa-00a4-479d-8a27-3b242afa14cd plain 3.5 B4B0A7
b060cf8e-dc9a-40cf-9824-444a2a5e7c1e service 9.5 BCB6AD
b24bb06a-21c6-4e00-8148-86687323af28 plain 5.5 B4B0A7
b517a6a0-a69a-4dbc-8a6c-3d0b97bbefe7 plain+canopy 3 C9C6BF
b8c15f6a-7f5f-476b-a7d7-6718af503a04 service 4.5 B4B0A7
bad2969d-c6cb-492f-aa65-0c6471e8c87b service 3 A69F90
bd5c23f0-1593-4ee5-85eb-5c4a3c95948f plain 3.5 B4B0A7
bde77673-dcf4-4c21-968a-4901d771ceb6 plain+canopy 3 3E5C99
bfb11b7c-c338-40e9-9121-a4b509384b06 plain+canopy 3 3E5C99
c1724fb1-980f-4f81-a30b-d28441ebc65d plain 11 B4B0A7
c1a4f2a8-6b0e-4a58-a72d-54656a0a44c4 plain 3.5 B4B0A7
c35a39c1-9a26-45b9-9332-896c35bde6ad plain+canopy 9 BDB8AA
c3a26087-5e12-4b14-9245-87a9faaefa18 service 3.5 B4B0A7
c6db1ce1-4fb2-4eed-b99f-727728317ee5 plain+canopy 3 3E5C99
c7884ea9-6900-48b5-9460-7d4575f413fa plain+canopy 3 C9C6BF
c87d13f3-ed90-4154-babc-a19b5fdadd2c plain+canopy 3 C9C6BF
ca3da988-a06f-4f8c-9017-c687f85b506d plain+canopy 3 3E5C99
ca8ab2d7-3b99-4500-aaa0-c0bba927ccf9 plain 4 B4B0A7
cb28806a-f892-4934-ab85-433244b553cf plain 3.5 B4B0A7
cc265069-b1a1-4f55-baed-dea48191585e plain 3.5 B4B0A7
cc91d23e-b315-47e4-a7fc-73f01bd282c4 plain+canopy 3 3E5C99
ccdb577c-f08e-4bf5-beb4-ff6c99ad88e7 plain 37 A09689
cf9648ae-8ad2-4290-916d-5fb61b4018ea plain+canopy 3 3E5C99
d2902133-a3c0-425b-b4e5-478c6c43ba7f plain 7.5 B4B0A7
d4423abf-7326-4886-b75a-883ed75e6479 service 3.5 B4B0A7
d4e2e776-5a03-4a49-a93b-6b6406c540c9 plain 3.5 B4B0A7
d71971c9-8f13-42b2-b624-439c65a96650 plain 3.5 B4B0A7
da536f25-3730-4b10-b5b6-f42bcb5ef4bf service 4.5 B4B0A7
e15a58a1-762a-46da-80a3-cf7ec40da691 plain+canopy 3 3E5C99
e731a1ab-517e-49c9-b3b5-7fdd7a32c065 plain 3.5 B4B0A7
e7a63101-9f08-45bd-a551-1a31e37844b1 plain+canopy 3 C9C6BF
e85ac1f5-4dc4-40e7-958f-be07aaaeb952 plain 3.5 B4B0A7
e9943773-50e5-4cfd-94b2-5e3d08b5794b plain+canopy 3 C9C6BF
ed0634ee-7420-4109-a1ac-4d0219dca896 plain+canopy 3 C9C6BF
ed232662-a191-4da1-ab3a-bcae94ab9832 service 9 95948E
edecbfe7-da37-443f-ae25-eda3c9516e02 plain+canopy 3 3E5C99
ee768bb2-f424-4bf5-872c-ef929dc2f833 front 12.5 C0BDB3
ef3bdd8d-bfa8-41a5-8188-c8e3ab79c0f9 plain+canopy 3 3E5C99
f27bb150-2386-4cb7-aba8-aaf2ec2c2090 plain+canopy 3 C9C6BF
f4be7872-e41e-416f-897a-c074a32abf6a plain 3 B4B0A7
f8524c41-95d6-4b4b-a3f5-47bd95f95597 plain 3.5 B4B0A7
f8afac7c-3c06-4b56-b814-32bcdd47694f plain 10 B4B0A7
f8dc627c-7f86-45b3-b2ca-de792ea44346 service 3 B4B0A7
f9d3de85-7dcb-4941-8ac9-40f6cdcf299e plain 3.5 B4B0A7
fdeb0ff2-5762-48c6-8ce2-36656dd0b03d plain+canopy 3 C9C6BF"""
