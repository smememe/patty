// Written by tools/wip-arrange: what lies on a WIP image before anything is changed, for each taste.
// `at` is the corner or side it belongs to (-1, 0 or 1 across and down), and `inset` how far it is from there, in units of the
// short side: the middle of a stamp, the outer end of a text. `tall` and `wide` are the places in those shapes, where they differ.
// `what` is 'account' or 'day'; the color 'ink' is that of the tone, and 'light' the one for a text on something dark.
export const WIP_LAYOUTS = {
  "simple": [
    {"what": "account", "font": "Abel", "color": "light", "at": [0, 1], "inset": [0, 0.0539], "size": 0.027, "tall": {"at": [0, 1], "inset": [0, 0.055], "size": 0.0346}, "wide": {"at": [0, 1], "inset": [0, 0.055], "size": 0.0363}},
    {"stamp": "simple-wip", "at": [-1, 1], "inset": [0.2113, 0.1678], "size": 0.2901, "tall": {"at": [-1, 1], "inset": [0.2319, 0.1699], "size": 0.2825}, "wide": {"at": [-1, 1], "inset": [0.3066, 0.1783], "size": 0.3689}},
    {"stamp": "simple-checklist", "at": [1, -1], "inset": [0.14, 0.22], "size": 0.22, "tall": {"at": [1, -1], "inset": [0.1377, 0.2231], "size": 0.2637}, "wide": {"at": [1, -1], "inset": [0.1383, 0.2318], "size": 0.2536}},
    {"stamp": "simple-check", "at": [1, -1], "inset": [0.1266, 0.1111], "size": 0.0332, "tall": {"at": [1, -1], "inset": [0.1145, 0.0922], "size": 0.0467}, "wide": {"at": [1, -1], "inset": [0.122, 0.1038], "size": 0.0416}},
    {"stamp": "simple-check", "at": [1, -1], "inset": [0.1263, 0.1608], "size": 0.0328, "tall": {"at": [1, -1], "inset": [0.1145, 0.1576], "size": 0.0467}, "wide": {"at": [1, -1], "inset": [0.1199, 0.1679], "size": 0.0421}},
    {"stamp": "simple-scribble", "at": [-1, 1], "inset": [0.2113, 0.1237], "size": 0.7326, "angle": -10.1101, "tall": {"at": [-1, 1], "inset": [0.2096, 0.1156], "size": 0.6662, "angle": -9.2613}, "wide": {"at": [-1, 1], "inset": [0.3391, 0.1228], "size": 0.9614, "angle": -7.8186}},
    {"stamp": "simple-label", "at": [1, 1], "inset": [0.179, 0.1237], "size": 0.1705, "tall": {"at": [1, 1], "inset": [0.2059, 0.1335], "size": 0.1919}, "wide": {"at": [1, 1], "inset": [0.2089, 0.1476], "size": 0.2154}},
    {"stamp": "simple-ok", "at": [1, 0], "inset": [0.1821, -0.1065], "size": 0.1362, "angle": 11.1625, "tall": {"at": [1, -1], "inset": [0.199, 0.4517], "size": 0.1859, "angle": 15.8633}, "wide": {"at": [1, 0], "inset": [0.2132, -0.0707], "size": 0.2034, "angle": 14.5684}},
    {"what": "day", "font": "Abel", "color": "light", "at": [1, 1], "inset": [0.1209, 0.1237], "size": 0.027, "tall": {"at": [1, 1], "inset": [0.1479, 0.1335], "size": 0.027}, "wide": {"at": [1, 1], "inset": [0.1393, 0.1476], "size": 0.0323}}
  ],
  "cute": [
    {"what": "account", "font": "Fredoka", "color": "ink", "at": [-1, 1], "inset": [0.02, 0.026], "size": 0.031},
    {"stamp": "cute-bow", "at": [-1, -1], "inset": [0.1131, 0.1205], "size": 0.1871, "angle": -22.355, "tall": {"at": [-1, -1], "inset": [0.1387, 0.1395], "size": 0.2081, "angle": -18.3661}, "wide": {"at": [-1, -1], "inset": [0.1444, 0.1491], "size": 0.2335, "angle": -27.6816}},
    {"stamp": "cute-stars", "at": [1, 1], "inset": [0.0941, 0.1413], "size": 0.118, "angle": -16.5413, "tall": {"at": [1, 1], "inset": [0.0925, 0.307], "size": 0.1402, "angle": -10.1258}, "wide": {"at": [1, 1], "inset": [0.0923, 0.2038], "size": 0.1375, "angle": -11.7214}},
    {"stamp": "cute-sparkle", "at": [1, 0], "inset": [0.1767, -0.0217], "size": 0.1489, "tall": {"at": [1, 0], "inset": [0.1753, 0.0243], "size": 0.15}, "wide": {"at": [1, 0], "inset": [0.1664, -0.0466], "size": 0.15}},
    {"stamp": "cute-bear", "at": [-1, 1], "inset": [0.1001, 0.2928], "size": 0.2023, "angle": 9.5647, "tall": {"at": [-1, 1], "inset": [0.1085, 0.346], "size": 0.2499, "angle": 13.0629}, "wide": {"at": [-1, 1], "inset": [0.12, 0.2336], "size": 0.2343, "angle": 20.2514}},
    {"stamp": "cute-ribbon", "at": [0, 1], "inset": [0, 0.0727], "size": 0.5592, "tall": {"at": [0, 1], "inset": [0, 0.083], "size": 0.613}, "wide": {"at": [0, 1], "inset": [0, 0.0651], "size": 0.6565}},
    {"what": "day", "font": "Fredoka", "color": "ink", "at": [1, 1], "inset": [0.02, 0.0286], "size": 0.031}
  ],
  "cool": [
    {"what": "account", "font": "DotGothic16 Latin", "color": "light", "at": [-1, 1], "inset": [0.0252, 0.0907], "size": 0.024, "tall": {"at": [-1, 1], "inset": [0.0366, 0.1135], "size": 0.028}, "wide": {"at": [-1, 1], "inset": [0.0283, 0.1222], "size": 0.028}},
    {"stamp": "cool-wip", "at": [1, -1], "inset": [0.1187, 0.1692], "size": 0.1509, "angle": 24.5633, "tall": {"at": [1, -1], "inset": [0.1669, 0.1967], "size": 0.2219, "angle": 19.048}, "wide": {"at": [1, -1], "inset": [0.1653, 0.2098], "size": 0.2145, "angle": 28.0343}},
    {"stamp": "cool-arrow", "at": [-1, -1], "inset": [0.2008, 0.1162], "size": 0.073, "angle": -11.9451, "tall": {"at": [-1, -1], "inset": [0.2465, 0.1482], "size": 0.0961, "angle": -10.753}, "wide": {"at": [-1, -1], "inset": [0.2107, 0.1444], "size": 0.106, "angle": -9.2912}},
    {"stamp": "cool-window", "at": [-1, 1], "inset": [0.152, 0.3002], "size": 0.2728, "angle": 14.5678, "tall": {"at": [-1, 1], "inset": [0.1943, 0.2723], "size": 0.3441, "angle": 16.1452}, "wide": {"at": [-1, 1], "inset": [0.2059, 0.3033], "size": 0.3407, "angle": 19.7953}},
    {"stamp": "cool-folder", "at": [-1, -1], "inset": [0.0922, 0.083], "size": 0.1396, "tall": {"at": [-1, -1], "inset": [0.1184, 0.1042], "size": 0.1634}, "wide": {"at": [-1, -1], "inset": [0.1024, 0.0973], "size": 0.1481}},
    {"stamp": "cool-cross", "at": [-1, 0], "inset": [0.075, 0.1458], "size": 0.0555, "angle": -8.3958, "tall": {"at": [-1, 1], "inset": [0.1046, 0.3473], "size": 0.0788, "angle": -11.9658}, "wide": {"at": [-1, 0], "inset": [0.1114, 0.1222], "size": 0.0707, "angle": -14.2321}},
    {"stamp": "cool-burst", "at": [1, 1], "inset": [0.1313, 0.1094], "size": 0.2287, "angle": 17.3908, "tall": {"at": [1, 1], "inset": [0.1183, 0.1284], "size": 0.2299, "angle": 18.7068}, "wide": {"at": [1, 1], "inset": [0.1494, 0.1455], "size": 0.2893, "angle": 13.653}},
    {"what": "day", "font": "DotGothic16 Latin", "color": "light", "at": [-1, 1], "inset": [0.0252, 0.0601], "size": 0.0213, "tall": {"at": [-1, 1], "inset": [0.0366, 0.0711], "size": 0.0248}, "wide": {"at": [-1, 1], "inset": [0.0283, 0.0776], "size": 0.0248}}
  ]
};
