use super::*;
const COEFFICIENTS: [u8; 1056] = [
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 253, 136, 254, 255, 228,
    219, 128, 128, 128, 128, 128, 189, 129, 242, 255, 227, 213, 255, 219, 128, 128, 128, 106, 126,
    227, 252, 214, 209, 255, 255, 128, 128, 128, 1, 98, 248, 255, 236, 226, 255, 255, 128, 128,
    128, 181, 133, 238, 254, 221, 234, 255, 154, 128, 128, 128, 78, 134, 202, 247, 198, 180, 255,
    219, 128, 128, 128, 1, 185, 249, 255, 243, 255, 128, 128, 128, 128, 128, 184, 150, 247, 255,
    236, 224, 128, 128, 128, 128, 128, 77, 110, 216, 255, 236, 230, 128, 128, 128, 128, 128, 1,
    101, 251, 255, 241, 255, 128, 128, 128, 128, 128, 170, 139, 241, 252, 236, 209, 255, 255, 128,
    128, 128, 37, 116, 196, 243, 228, 255, 255, 255, 128, 128, 128, 1, 204, 254, 255, 245, 255,
    128, 128, 128, 128, 128, 207, 160, 250, 255, 238, 128, 128, 128, 128, 128, 128, 102, 103, 231,
    255, 211, 171, 128, 128, 128, 128, 128, 1, 152, 252, 255, 240, 255, 128, 128, 128, 128, 128,
    177, 135, 243, 255, 234, 225, 128, 128, 128, 128, 128, 80, 129, 211, 255, 194, 224, 128, 128,
    128, 128, 128, 1, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128, 246, 1, 255, 128, 128, 128,
    128, 128, 128, 128, 128, 255, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 198, 35, 237,
    223, 193, 187, 162, 160, 145, 155, 62, 131, 45, 198, 221, 172, 176, 220, 157, 252, 221, 1, 68,
    47, 146, 208, 149, 167, 221, 162, 255, 223, 128, 1, 149, 241, 255, 221, 224, 255, 255, 128,
    128, 128, 184, 141, 234, 253, 222, 220, 255, 199, 128, 128, 128, 81, 99, 181, 242, 176, 190,
    249, 202, 255, 255, 128, 1, 129, 232, 253, 214, 197, 242, 196, 255, 255, 128, 99, 121, 210,
    250, 201, 198, 255, 202, 128, 128, 128, 23, 91, 163, 242, 170, 187, 247, 210, 255, 255, 128, 1,
    200, 246, 255, 234, 255, 128, 128, 128, 128, 128, 109, 178, 241, 255, 231, 245, 255, 255, 128,
    128, 128, 44, 130, 201, 253, 205, 192, 255, 255, 128, 128, 128, 1, 132, 239, 251, 219, 209,
    255, 165, 128, 128, 128, 94, 136, 225, 251, 218, 190, 255, 255, 128, 128, 128, 22, 100, 174,
    245, 186, 161, 255, 199, 128, 128, 128, 1, 182, 249, 255, 232, 235, 128, 128, 128, 128, 128,
    124, 143, 241, 255, 227, 234, 128, 128, 128, 128, 128, 35, 77, 181, 251, 193, 211, 255, 205,
    128, 128, 128, 1, 157, 247, 255, 236, 231, 255, 255, 128, 128, 128, 121, 141, 235, 255, 225,
    227, 255, 255, 128, 128, 128, 45, 99, 188, 251, 195, 217, 255, 224, 128, 128, 128, 1, 1, 251,
    255, 213, 255, 128, 128, 128, 128, 128, 203, 1, 248, 255, 255, 128, 128, 128, 128, 128, 128,
    137, 1, 177, 255, 224, 255, 128, 128, 128, 128, 128, 253, 9, 248, 251, 207, 208, 255, 192, 128,
    128, 128, 175, 13, 224, 243, 193, 185, 249, 198, 255, 255, 128, 73, 17, 171, 221, 161, 179,
    236, 167, 255, 234, 128, 1, 95, 247, 253, 212, 183, 255, 255, 128, 128, 128, 239, 90, 244, 250,
    211, 209, 255, 255, 128, 128, 128, 155, 77, 195, 248, 188, 195, 255, 255, 128, 128, 128, 1, 24,
    239, 251, 218, 219, 255, 205, 128, 128, 128, 201, 51, 219, 255, 196, 186, 128, 128, 128, 128,
    128, 69, 46, 190, 239, 201, 218, 255, 228, 128, 128, 128, 1, 191, 251, 255, 255, 128, 128, 128,
    128, 128, 128, 223, 165, 249, 255, 213, 255, 128, 128, 128, 128, 128, 141, 124, 248, 255, 255,
    128, 128, 128, 128, 128, 128, 1, 16, 248, 255, 255, 128, 128, 128, 128, 128, 128, 190, 36, 230,
    255, 236, 255, 128, 128, 128, 128, 128, 149, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128, 1,
    226, 255, 128, 128, 128, 128, 128, 128, 128, 128, 247, 192, 255, 128, 128, 128, 128, 128, 128,
    128, 128, 240, 128, 255, 128, 128, 128, 128, 128, 128, 128, 128, 1, 134, 252, 255, 255, 128,
    128, 128, 128, 128, 128, 213, 62, 250, 255, 255, 128, 128, 128, 128, 128, 128, 55, 93, 255,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 202, 24, 213, 235, 186, 191, 220, 160, 240, 175, 255, 126, 38, 182, 232, 169,
    184, 228, 174, 255, 187, 128, 61, 46, 138, 219, 151, 178, 240, 170, 255, 216, 128, 1, 112, 230,
    250, 199, 191, 247, 159, 255, 255, 128, 166, 109, 228, 252, 211, 215, 255, 174, 128, 128, 128,
    39, 77, 162, 232, 172, 180, 245, 178, 255, 255, 128, 1, 52, 220, 246, 198, 199, 249, 220, 255,
    255, 128, 124, 74, 191, 243, 183, 193, 250, 221, 255, 255, 128, 24, 71, 130, 219, 154, 170,
    243, 182, 255, 255, 128, 1, 182, 225, 249, 219, 240, 255, 224, 128, 128, 128, 149, 150, 226,
    252, 216, 205, 255, 171, 128, 128, 128, 28, 108, 170, 242, 183, 194, 254, 223, 255, 255, 128,
    1, 81, 230, 252, 204, 203, 255, 192, 128, 128, 128, 123, 102, 209, 247, 188, 196, 255, 233,
    128, 128, 128, 20, 95, 153, 243, 164, 173, 255, 203, 128, 128, 128, 1, 222, 248, 255, 216, 213,
    128, 128, 128, 128, 128, 168, 175, 246, 252, 235, 205, 255, 255, 128, 128, 128, 47, 116, 215,
    255, 211, 212, 255, 255, 128, 128, 128, 1, 121, 236, 253, 212, 214, 255, 255, 128, 128, 128,
    141, 84, 213, 252, 201, 202, 255, 219, 128, 128, 128, 42, 80, 160, 240, 162, 185, 255, 205,
    128, 128, 128, 1, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128, 244, 1, 255, 128, 128, 128,
    128, 128, 128, 128, 128, 238, 1, 255, 128, 128, 128, 128, 128, 128, 128, 128,
];
const COEFFICIENTUPDATES: [u8; 1056] = [
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 176, 246, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 223, 241, 252, 255, 255, 255, 255, 255, 255, 255, 255, 249, 253,
    253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 244, 252, 255, 255, 255, 255, 255, 255, 255,
    255, 234, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 253, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 246, 254, 255, 255, 255, 255, 255, 255, 255, 255, 239, 253, 254, 255,
    255, 255, 255, 255, 255, 255, 255, 254, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    248, 254, 255, 255, 255, 255, 255, 255, 255, 255, 251, 255, 254, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 253, 254, 255, 255, 255,
    255, 255, 255, 255, 255, 251, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 254, 255, 254,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 254, 253, 255, 254, 255, 255, 255, 255, 255, 255,
    250, 255, 254, 255, 254, 255, 255, 255, 255, 255, 255, 254, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 217, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 225, 252, 241, 253, 255, 255, 254, 255, 255, 255,
    255, 234, 250, 241, 250, 253, 255, 253, 254, 255, 255, 255, 255, 254, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 223, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 238, 253, 254, 254,
    255, 255, 255, 255, 255, 255, 255, 255, 248, 254, 255, 255, 255, 255, 255, 255, 255, 255, 249,
    254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 247, 254, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 253, 254,
    255, 255, 255, 255, 255, 255, 255, 255, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 254, 254, 255, 255, 255, 255, 255,
    255, 255, 255, 253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 254, 253, 255, 255, 255, 255, 255, 255, 255, 255, 250, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 186, 251, 250, 255,
    255, 255, 255, 255, 255, 255, 255, 234, 251, 244, 254, 255, 255, 255, 255, 255, 255, 255, 251,
    251, 243, 253, 254, 255, 254, 255, 255, 255, 255, 255, 253, 254, 255, 255, 255, 255, 255, 255,
    255, 255, 236, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255, 251, 253, 253, 254, 254, 255,
    255, 255, 255, 255, 255, 255, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 254, 254, 254,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 254, 254, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 248, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 250, 254, 252, 254, 255, 255, 255, 255, 255, 255, 255, 248, 254, 249,
    253, 255, 255, 255, 255, 255, 255, 255, 255, 253, 253, 255, 255, 255, 255, 255, 255, 255, 255,
    246, 253, 253, 255, 255, 255, 255, 255, 255, 255, 255, 252, 254, 251, 254, 254, 255, 255, 255,
    255, 255, 255, 255, 254, 252, 255, 255, 255, 255, 255, 255, 255, 255, 248, 254, 253, 255, 255,
    255, 255, 255, 255, 255, 255, 253, 255, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 251,
    254, 255, 255, 255, 255, 255, 255, 255, 255, 245, 251, 254, 255, 255, 255, 255, 255, 255, 255,
    255, 253, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 251, 253, 255, 255, 255, 255,
    255, 255, 255, 255, 252, 253, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 254, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 252, 255, 255, 255, 255, 255, 255, 255, 255, 255, 249,
    255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 254, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 253, 255, 255, 255, 255, 255, 255, 255, 255, 250, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
];
const BLOCKMODES: [u8; 900] = [
    231, 120, 48, 89, 115, 113, 120, 152, 112, 152, 179, 64, 126, 170, 118, 46, 70, 95, 175, 69,
    143, 80, 85, 82, 72, 155, 103, 56, 58, 10, 171, 218, 189, 17, 13, 152, 114, 26, 17, 163, 44,
    195, 21, 10, 173, 121, 24, 80, 195, 26, 62, 44, 64, 85, 144, 71, 10, 38, 171, 213, 144, 34, 26,
    170, 46, 55, 19, 136, 160, 33, 206, 71, 63, 20, 8, 114, 114, 208, 12, 9, 226, 81, 40, 11, 96,
    182, 84, 29, 16, 36, 134, 183, 89, 137, 98, 101, 106, 165, 148, 72, 187, 100, 130, 157, 111,
    32, 75, 80, 66, 102, 167, 99, 74, 62, 40, 234, 128, 41, 53, 9, 178, 241, 141, 26, 8, 107, 74,
    43, 26, 146, 73, 166, 49, 23, 157, 65, 38, 105, 160, 51, 52, 31, 115, 128, 104, 79, 12, 27,
    217, 255, 87, 17, 7, 87, 68, 71, 44, 114, 51, 15, 186, 23, 47, 41, 14, 110, 182, 183, 21, 17,
    194, 66, 45, 25, 102, 197, 189, 23, 18, 22, 88, 88, 147, 150, 42, 46, 45, 196, 205, 43, 97,
    183, 117, 85, 38, 35, 179, 61, 39, 53, 200, 87, 26, 21, 43, 232, 171, 56, 34, 51, 104, 114,
    102, 29, 93, 77, 39, 28, 85, 171, 58, 165, 90, 98, 64, 34, 22, 116, 206, 23, 34, 43, 166, 73,
    107, 54, 32, 26, 51, 1, 81, 43, 31, 68, 25, 106, 22, 64, 171, 36, 225, 114, 34, 19, 21, 102,
    132, 188, 16, 76, 124, 62, 18, 78, 95, 85, 57, 50, 48, 51, 193, 101, 35, 159, 215, 111, 89, 46,
    111, 60, 148, 31, 172, 219, 228, 21, 18, 111, 112, 113, 77, 85, 179, 255, 38, 120, 114, 40, 42,
    1, 196, 245, 209, 10, 25, 109, 88, 43, 29, 140, 166, 213, 37, 43, 154, 61, 63, 30, 155, 67, 45,
    68, 1, 209, 100, 80, 8, 43, 154, 1, 51, 26, 71, 142, 78, 78, 16, 255, 128, 34, 197, 171, 41,
    40, 5, 102, 211, 183, 4, 1, 221, 51, 50, 17, 168, 209, 192, 23, 25, 82, 138, 31, 36, 171, 27,
    166, 38, 44, 229, 67, 87, 58, 169, 82, 115, 26, 59, 179, 63, 59, 90, 180, 59, 166, 93, 73, 154,
    40, 40, 21, 116, 143, 209, 34, 39, 175, 47, 15, 16, 183, 34, 223, 49, 45, 183, 46, 17, 33, 183,
    6, 98, 15, 32, 183, 57, 46, 22, 24, 128, 1, 54, 17, 37, 65, 32, 73, 115, 28, 128, 23, 128, 205,
    40, 3, 9, 115, 51, 192, 18, 6, 223, 87, 37, 9, 115, 59, 77, 64, 21, 47, 104, 55, 44, 218, 9,
    54, 53, 130, 226, 64, 90, 70, 205, 40, 41, 23, 26, 57, 54, 57, 112, 184, 5, 41, 38, 166, 213,
    30, 34, 26, 133, 152, 116, 10, 32, 134, 39, 19, 53, 221, 26, 114, 32, 73, 255, 31, 9, 65, 234,
    2, 15, 1, 118, 73, 75, 32, 12, 51, 192, 255, 160, 43, 51, 88, 31, 35, 67, 102, 85, 55, 186, 85,
    56, 21, 23, 111, 59, 205, 45, 37, 192, 55, 38, 70, 124, 73, 102, 1, 34, 98, 125, 98, 42, 88,
    104, 85, 117, 175, 82, 95, 84, 53, 89, 128, 100, 113, 101, 45, 75, 79, 123, 47, 51, 128, 81,
    171, 1, 57, 17, 5, 71, 102, 57, 53, 41, 49, 38, 33, 13, 121, 57, 73, 26, 1, 85, 41, 10, 67,
    138, 77, 110, 90, 47, 114, 115, 21, 2, 10, 102, 255, 166, 23, 6, 101, 29, 16, 10, 85, 128, 101,
    196, 26, 57, 18, 10, 102, 102, 213, 34, 20, 43, 117, 20, 15, 36, 163, 128, 68, 1, 26, 102, 61,
    71, 37, 34, 53, 31, 243, 192, 69, 60, 71, 38, 73, 119, 28, 222, 37, 68, 45, 128, 34, 1, 47, 11,
    245, 171, 62, 17, 19, 70, 146, 85, 55, 62, 70, 37, 43, 37, 154, 100, 163, 85, 160, 1, 63, 9,
    92, 136, 28, 64, 32, 201, 85, 75, 15, 9, 9, 64, 255, 184, 119, 16, 86, 6, 28, 5, 64, 255, 25,
    248, 1, 56, 8, 17, 132, 137, 255, 55, 116, 128, 58, 15, 20, 82, 135, 57, 26, 121, 40, 164, 50,
    31, 137, 154, 133, 25, 35, 218, 51, 103, 44, 131, 131, 123, 31, 6, 158, 86, 40, 64, 135, 148,
    224, 45, 183, 128, 22, 26, 17, 131, 240, 154, 14, 1, 209, 45, 16, 21, 91, 64, 222, 7, 1, 197,
    56, 21, 39, 155, 60, 138, 23, 102, 213, 83, 12, 13, 54, 192, 255, 68, 47, 28, 85, 26, 85, 85,
    128, 128, 32, 146, 171, 18, 11, 7, 63, 144, 171, 4, 4, 246, 35, 27, 10, 146, 174, 171, 12, 26,
    128, 190, 80, 35, 99, 180, 80, 126, 54, 45, 85, 126, 47, 87, 176, 51, 41, 20, 32, 101, 75, 128,
    139, 118, 146, 116, 128, 85, 56, 41, 15, 176, 236, 85, 37, 9, 62, 71, 30, 17, 119, 118, 255,
    17, 18, 138, 101, 38, 60, 138, 55, 70, 43, 26, 142, 146, 36, 19, 30, 171, 255, 97, 27, 20, 138,
    45, 61, 62, 219, 1, 81, 188, 64, 32, 41, 20, 117, 151, 142, 20, 21, 163, 112, 19, 12, 61, 195,
    128, 48, 4, 24,
];
const DCSTEPS: [i32; 128] = [
    4, 5, 6, 7, 8, 9, 10, 10, 11, 12, 13, 14, 15, 16, 17, 17, 18, 19, 20, 20, 21, 21, 22, 22, 23,
    23, 24, 25, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 37, 38, 39, 40, 41, 42, 43, 44,
    45, 46, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67,
    68, 69, 70, 71, 72, 73, 74, 75, 76, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 91,
    93, 95, 96, 98, 100, 101, 102, 104, 106, 108, 110, 112, 114, 116, 118, 122, 124, 126, 128, 130,
    132, 134, 136, 138, 140, 143, 145, 148, 151, 154, 157,
];
const ACSTEPS: [i32; 128] = [
    4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28,
    29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52,
    53, 54, 55, 56, 57, 58, 60, 62, 64, 66, 68, 70, 72, 74, 76, 78, 80, 82, 84, 86, 88, 90, 92, 94,
    96, 98, 100, 102, 104, 106, 108, 110, 112, 114, 116, 119, 122, 125, 128, 131, 134, 137, 140,
    143, 146, 149, 152, 155, 158, 161, 164, 167, 170, 173, 177, 181, 185, 189, 193, 197, 201, 205,
    209, 213, 217, 221, 225, 229, 234, 239, 245, 249, 254, 259, 264, 269, 274, 279, 284,
];
const STEPS: [[usize; 16]; 10] = steps();
const fn steps() -> [[usize; 16]; 10] {
    let mut out = [[0; 16]; 10];
    let mut i = 32;
    while i < 160 {
        let (mode, y, x) = (i / 16, i / 4 % 4, i % 4);
        out[mode][i % 16] = match mode {
            2 => 6 + x,
            3 => 4 - y,
            4 => 5 + x - y,
            5 if x < y / 2 => 6 - y,
            5 => 5 + x - y / 2 + if y % 2 == 0 { 16 } else { 0 },
            6 => 7 + x + y,
            7 if x == 3 && y > 1 => 9 + y,
            7 => x + y / 2 + if y % 2 == 0 { 22 } else { 7 },
            8 if y < x / 2 => 4 + x,
            8 => {
                if x % 2 == 0 {
                    20 - y + x / 2
                } else {
                    5 - y + x / 2
                }
            }
            _ => {
                let k = x + y * 2;
                if k > 5 {
                    0
                } else {
                    3 - k / 2 + if k % 2 == 0 { 16 } else { 0 }
                }
            }
        };
        i += 1
    }
    out
}
struct Reader<'a> {
    data: &'a [u8],
    value: u64,
    range: u64,
    bits: i32,
    overrun: bool,
}
impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            value: 0,
            range: 254,
            bits: -8,
            overrun: false,
        }
    }
    #[inline]
    fn fill(&mut self) {
        if let Some(bytes) = self.data.first_chunk() {
            self.value = self.value << 48 | u64::from_be_bytes(*bytes) >> 16;
            self.bits += 48;
            self.data = &self.data[6..];
            return;
        }
        let n = self.data.len().min(6);
        if n == 0 {
            self.overrun = true;
            self.value <<= 8;
            self.bits += 8
        }
        for &x in &self.data[..n] {
            self.value = self.value << 8 | u64::from(x);
            self.bits += 8
        }
        self.data = &self.data[n..]
    }
    #[inline]
    fn bit(&mut self, p: u8) -> bool {
        if self.bits < 0 {
            self.fill()
        }
        let cut = self.range * u64::from(p) >> 8;
        let high = self.value >> self.bits > cut;
        if high {
            self.value -= (cut + 1) << self.bits;
            self.range -= cut
        } else {
            self.range = cut + 1
        }
        let shift = self.range.leading_zeros() - 56;
        self.range = (self.range << shift) - 1;
        self.bits -= shift as i32;
        high
    }
    #[inline]
    fn signed(&mut self, value: i32) -> i32 {
        if self.bits < 0 {
            self.fill()
        }
        let cut = self.range >> 1;
        let minus = -i64::from(self.value >> self.bits > cut) as u64;
        self.value -= (cut + 1) << self.bits & minus;
        self.range = self.range.wrapping_add(minus) | 1;
        self.bits -= 1;
        (value ^ minus as i32).wrapping_sub(minus as i32)
    }
    fn num(&mut self, n: usize) -> i32 {
        (0..n).fold(0, |v, _| v * 2 + i32::from(self.bit(128)))
    }
    fn optional(&mut self, n: usize) -> i32 {
        if !self.bit(128) {
            return 0;
        }
        let v = self.num(n);
        if self.bit(128) { -v } else { v }
    }
    fn mode(&mut self, start: usize) -> usize {
        let mut b = |i: usize| self.bit(BLOCKMODES[start + i]);
        if !b(0) {
            0
        } else if !b(1) {
            1
        } else if !b(2) {
            2
        } else if !b(3) {
            if !b(4) { 3 } else { 4 + usize::from(b(5)) }
        } else if !b(6) {
            6
        } else if !b(7) {
            7
        } else {
            8 + usize::from(b(8))
        }
    }
    #[inline(never)]
    fn large(&mut self, p: &[u8; 11]) -> i32 {
        if !self.bit(p[3]) {
            return if !self.bit(p[4]) {
                2
            } else {
                3 + i32::from(self.bit(p[5]))
            };
        }
        if !self.bit(p[6]) {
            return if !self.bit(p[7]) {
                5 + i32::from(self.bit(159))
            } else {
                7 + 2 * i32::from(self.bit(165)) + i32::from(self.bit(145))
            };
        }
        let high = usize::from(self.bit(p[8]));
        let k = 2 * high + usize::from(self.bit(p[9 + high]));
        let probs: [&[u8]; 4] = [
            &[173, 148, 140],
            &[176, 155, 140, 135],
            &[180, 157, 141, 134, 130],
            &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129],
        ];
        probs[k]
            .iter()
            .fold(0, |v, &p| v * 2 + i32::from(self.bit(p)))
            + 3
            + (8 << k)
    }
    fn block(
        &mut self,
        odds: &[u8; 1056],
        kind: usize,
        context: usize,
        mut i: usize,
        scale: [i32; 2],
        values: &mut [i16; 16],
    ) -> usize {
        const ORDER: [usize; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
        const BANDS: [usize; 17] = [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 0];
        let odds: &[[[u8; 11]; 3]; 8] = &odds.as_chunks().0.as_chunks().0.as_chunks().0[kind];
        let mut r = Self {
            data: self.data,
            ..*self
        };
        let mut p = &odds[BANDS[i]][context];
        while i < 16 && r.bit(p[0]) {
            while !r.bit(p[1]) {
                i += 1;
                if i == 16 {
                    *self = r;
                    return i;
                }
                p = &odds[BANDS[i]][0]
            }
            let large = r.bit(p[2]);
            let value = if large { r.large(p) } else { 1 };
            let signed = r.signed(value);
            values[ORDER[i]] = (signed * scale[usize::from(i > 0)]) as i16;
            i += 1;
            p = &odds[BANDS[i]][if large { 2 } else { 1 }]
        }
        *self = r;
        i
    }
    fn coefficients(
        &mut self,
        odds: &[u8; 1056],
        steps: [[i32; 2]; 3],
        detail: bool,
        top: &mut [usize; 9],
        left: &mut [usize; 9],
        values: &mut [[i16; 16]; 24],
    ) -> u32 {
        let mut filled = 0;
        if !detail {
            let mut avg = [0; 16];
            let n = self.block(odds, 1, top[8] + left[8], 0, steps[1], &mut avg);
            top[8] = usize::from(n != 0);
            left[8] = top[8];
            if n != 0 {
                let spread = |a: i32, b: i32, c: i32, d: i32| {
                    [a + d + b + c, a - d + b - c, a + d - b - c, a - d - b + c]
                };
                let v = avg.map(i32::from);
                let m: [_; 4] =
                    std::array::from_fn(|i| spread(v[i], v[4 + i], v[8 + i], v[12 + i]));
                for i in 0..4 {
                    for (j, x) in spread(m[0][i] + 3, m[1][i], m[2][i], m[3][i])
                        .into_iter()
                        .enumerate()
                    {
                        values[i * 4 + j][0] = (x >> 3) as i16
                    }
                }
            }
        }
        for (k, v) in values.iter_mut().enumerate() {
            let (a, b, kind, first, scale) = if k < 16 {
                (
                    k % 4,
                    k / 4,
                    if detail { 3 } else { 0 },
                    usize::from(!detail),
                    steps[0],
                )
            } else {
                let i = 4 + (k - 16) / 4 * 2;
                (i + k % 2, i + (k / 2) % 2, 2, 0, steps[2])
            };
            let n = self.block(odds, kind, top[a] + left[b], first, scale, v);
            top[a] = usize::from(n > first);
            left[b] = top[a];
            if n > 1 || v[0] != 0 {
                filled |= 1 << k
            }
        }
        filled
    }
}
#[derive(Clone, Copy, Default)]
struct Strength {
    limit: i32,
    inner: i32,
    sharp: i32,
}
struct Frame<'a> {
    w: usize,
    h: usize,
    header: Reader<'a>,
    tokens: Vec<Reader<'a>>,
    segment: Option<[u8; 3]>,
    skip: Option<u8>,
    odds: [u8; 1056],
    steps: [[[i32; 2]; 3]; 4],
    filter: [Strength; 8],
    simple: bool,
}
impl<'a> Frame<'a> {
    fn new(data: &'a [u8], limit: usize) -> Option<Self> {
        let tag = word(data, 0)? & 0xffffff;
        if tag & 1 != 0 || (tag >> 1) & 7 > 3 || tag & 16 == 0 || data.get(3..6)? != [157, 1, 42] {
            return None;
        }
        let dims = word(data, 6)?;
        let w = dims & 16383;
        let h = (dims >> 16) & 16383;
        if w == 0 || h == 0 || w * h > limit {
            return None;
        }
        let (meta, rest) = data[10..].split_at_checked(tag >> 5)?;
        let mut r = Reader::new(meta);
        r.num(2);
        let mut absolute = false;
        let mut q = [0; 4];
        let mut levels = [0; 4];
        let mut segment = None;
        if r.bit(128) {
            let map = r.bit(128);
            absolute = true;
            if r.bit(128) {
                absolute = r.bit(128);
                q = std::array::from_fn(|_| r.optional(7));
                levels = std::array::from_fn(|_| r.optional(6));
            }
            if map {
                segment = Some(std::array::from_fn(|_| {
                    if r.bit(128) { r.num(8) as u8 } else { 255 }
                }))
            }
        }
        let simple = r.bit(128);
        let level = r.num(6);
        let sharp = r.num(3);
        let mut key = 0;
        let mut block = 0;
        if r.bit(128) && r.bit(128) {
            for i in 0..8 {
                let delta = r.optional(6);
                if i == 0 {
                    key = delta
                } else if i == 4 {
                    block = delta
                }
            }
        }
        let count = 1usize << r.num(2);
        let mut offset = 3 * (count - 1);
        if offset >= rest.len() {
            return None;
        }
        let mut tokens = Vec::with_capacity(count);
        for i in 0..count {
            let mut n = rest.len() - offset;
            if i + 1 < count {
                n = n.min(word(rest, i * 3)? & 0xffffff)
            }
            tokens.push(Reader::new(&rest[offset..offset + n]));
            offset += n;
        }
        let base = r.num(7);
        let [a, b, c, d, e] = std::array::from_fn(|_| r.optional(4));
        let mut steps = [[[0; 2]; 3]; 4];
        let mut filter = [Strength::default(); 8];
        for i in 0..4 {
            let quant = q[i] + if absolute { 0 } else { base };
            let dc = |n: i32, top: i32| DCSTEPS[(quant + n).clamp(0, top) as usize];
            let ac = |n: i32| ACSTEPS[(quant + n).clamp(0, 127) as usize];
            steps[i] = [
                [dc(a, 127), ac(0)],
                [dc(b, 127) * 2, 8.max(ac(c) * 155 / 100)],
                [dc(d, 117), ac(e)],
            ];
            for j in 0..2 {
                let total = (levels[i]
                    + if absolute { 0 } else { level }
                    + key
                    + if j == 1 { block } else { 0 })
                .clamp(0, 63);
                if level > 0 && total > 0 {
                    let inner = if sharp == 0 {
                        total
                    } else {
                        (total >> if sharp > 4 { 2 } else { 1 })
                            .min(9 - sharp)
                            .max(1)
                    };
                    filter[2 * i + j] = Strength {
                        limit: 2 * total + inner,
                        inner: if simple { 0 } else { inner },
                        sharp: if total >= 40 {
                            2
                        } else {
                            i32::from(total >= 15)
                        },
                    }
                }
            }
        }
        r.bit(128);
        let mut odds = COEFFICIENTS;
        for (prob, p) in odds.iter_mut().zip(COEFFICIENTUPDATES) {
            if r.bit(p) {
                *prob = r.num(8) as u8
            }
        }
        let skip = if r.bit(128) {
            Some(r.num(8) as u8)
        } else {
            None
        };
        if r.overrun {
            return None;
        }
        Some(Self {
            w,
            h,
            header: r,
            tokens,
            segment,
            skip,
            odds,
            steps,
            filter,
            simple,
        })
    }
}
struct Plane {
    stride: usize,
    p: Vec<u8>,
}
fn byte(n: i32) -> u8 {
    n.clamp(0, 255) as u8
}
impl Plane {
    fn new(w: usize, h: usize) -> Self {
        let stride = w + 8;
        let mut p = vec![127; stride * (h + 1)];
        for row in p.chunks_exact_mut(stride).skip(1) {
            row[0] = 129
        }
        Self { stride, p }
    }
    fn at(&self, x: usize, y: usize) -> usize {
        (1 + y) * self.stride + 1 + x
    }
    fn predict<const N: usize>(&mut self, start: usize, mode: usize, top: bool, left: bool) {
        let s = self.stride;
        let mut above = [0; N];
        above.copy_from_slice(&self.p[start - s..][..N]);
        let corner = i16::from(self.p[start - s - 1]);
        let mut dc = 128;
        if mode == 0 && (top || left) {
            let count = (usize::from(top) + usize::from(left)) * N;
            let mut sum = count / 2;
            if top {
                sum += above.iter().map(|&v| usize::from(v)).sum::<usize>()
            }
            if left {
                let side = self.p[start - 1..].iter().step_by(s).take(N);
                sum += side.map(|&v| usize::from(v)).sum::<usize>()
            }
            dc = (sum / count) as u8
        }
        for line in self.p[start - 1..].chunks_mut(s).take(N) {
            let (l, line) = (line[0], &mut line[1..N + 1]);
            match mode {
                0 => line.fill(dc),
                1 => {
                    let change = i16::from(l) - corner;
                    for (v, t) in line.iter_mut().zip(above) {
                        *v = (i16::from(t) + change).clamp(0, 255) as u8
                    }
                }
                2 => line.copy_from_slice(&above),
                _ => line.fill(l),
            }
        }
    }
    fn detail(&mut self, start: usize, mode: usize, right: usize, last: bool) {
        let s = self.stride;
        let mut e = [0i32; 15];
        for i in 0..4 {
            e[4 - i] = self.p[start + i * s - 1].into();
            e[6 + i] = self.p[start - s + i].into();
            e[10 + i] = self.p[right + if last { 0 } else { i }].into();
        }
        e[0] = e[1];
        e[5] = self.p[start - s - 1].into();
        e[14] = e[13];
        let mut out = [[0; 4]; 4];
        if mode < 2 {
            let avg = (e[1..5].iter().sum::<i32>() + e[6..10].iter().sum::<i32>() + 4) / 8;
            for (y, line) in out.iter_mut().enumerate() {
                for (x, v) in line.iter_mut().enumerate() {
                    *v = byte(if mode == 0 {
                        avg
                    } else {
                        e[4 - y] + e[6 + x] - e[5]
                    })
                }
            }
        } else {
            let mut mixed = [0; 32];
            mixed[0] = e[1] as u8;
            for i in 1..14 {
                mixed[i] = ((e[i - 1] + 2 * e[i] + e[i + 1] + 2) >> 2) as u8;
                mixed[i + 16] = ((e[i] + e[i + 1] + 1) >> 1) as u8
            }
            for (v, step) in out.as_flattened_mut().iter_mut().zip(STEPS[mode]) {
                *v = mixed[step & 31]
            }
        }
        for (line, new) in self.p[start..].chunks_mut(s).zip(out) {
            line[..4].copy_from_slice(&new)
        }
    }
    fn add(&mut self, start: usize, v: &[i16; 16]) {
        let sum: i32 = v.iter().map(|&v| i32::from(v).abs()).sum();
        let changes = if sum == i32::from(v[0]).abs() {
            [((i32::from(v[0]) + 4) >> 3) as i16; 16]
        } else if sum <= SHORT_ROOM {
            let turned = turn_back(&flip(&turn_back(v, 0)), 4);
            flip(&turned).map(|v| v >> 3)
        } else {
            let rotate = |a: i64, b: i64, c: i64, d: i64| {
                let lo = ((b * 35468) >> 16) - ((d * 20091) >> 16) - d;
                let hi = ((b * 20091) >> 16) + b + ((d * 35468) >> 16);
                [a + c + hi, a - c + lo, a - c - lo, a + c - hi]
            };
            let v = v.map(i64::from);
            let [a, b, c, d] = std::array::from_fn(|i| rotate(v[i], v[i + 4], v[i + 8], v[i + 12]));
            let lines: [_; 4] = std::array::from_fn(|y| rotate(a[y] + 4, b[y], c[y], d[y]));
            std::array::from_fn(|i| (lines[i / 4][i % 4] >> 3).clamp(-255, 255) as i16)
        };
        let s = self.stride;
        let lines = &mut self.p[start..][..3 * s + 4];
        let mut block = [0; 16];
        for (y, line) in block.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            line.copy_from_slice(&lines[y * s..][..4])
        }
        change(&mut block, &changes);
        for (y, line) in block.as_chunks::<4>().0.iter().enumerate() {
            lines[y * s..][..4].copy_from_slice(line)
        }
    }
    fn filter<const N: usize, const AREA: usize>(
        &mut self,
        start: usize,
        vertical: bool,
        outer: bool,
        inner: bool,
        f: Strength,
    ) {
        let s = self.stride;
        for boundary in (0..N).step_by(4) {
            let edge = boundary == 0;
            if !(if edge { outer } else { inner }) {
                continue;
            }
            let limit = f.limit + if edge { 4 } else { 0 };
            let mut lines = [0; AREA];
            if vertical {
                let rows = &mut self.p[start + boundary * s - 4 * s..];
                for (line, row) in lines.as_chunks_mut::<N>().0.iter_mut().zip(rows.chunks(s)) {
                    line.copy_from_slice(&row[..N])
                }
                smooth::<N, AREA>(&mut lines, edge, limit, f);
                let changed = lines.as_chunks::<N>().0.iter().zip(rows.chunks_mut(s));
                for (line, row) in changed.skip(1).take(6) {
                    row[..N].copy_from_slice(line)
                }
            } else {
                let rows = &mut self.p[start + boundary - 4..];
                for (line, row) in lines.as_chunks_mut::<8>().0.iter_mut().zip(rows.chunks(s)) {
                    line.copy_from_slice(&row[..8])
                }
                for _ in 0..N.ilog2() {
                    lines = mix(&lines)
                }
                smooth::<N, AREA>(&mut lines, edge, limit, f);
                lines = mix(&mix(&mix(&lines)));
                for (line, row) in lines.as_chunks::<8>().0.iter().zip(rows.chunks_mut(s)) {
                    row[..8].copy_from_slice(line)
                }
            }
        }
    }
    fn chroma(&self, y: usize, w: usize, h: usize, sums: &mut Vec<u16>, out: &mut [u8]) {
        let row = |y: usize| &self.p[self.at(0, y)..][..w.div_ceil(2)];
        let other = if y % 2 == 0 {
            (y / 2).saturating_sub(1)
        } else {
            (y / 2 + 1).min((h - 1) / 2)
        };
        let sum = |(&n, &o): (&u8, &u8)| 3 * u16::from(n) + u16::from(o);
        sums.clear();
        sums.push(0);
        sums.extend(row(y / 2).iter().zip(row(other)).map(sum));
        sums[0] = sums[1];
        sums.push(sums[sums.len() - 1]);
        let sides = sums.iter().zip(&sums[2..]);
        let pairs = out.as_chunks_mut::<2>().0.iter_mut();
        for ((pair, &v), (&before, &after)) in pairs.zip(&sums[1..]).zip(sides) {
            *pair = [before, after].map(|side| ((3 * v + side + 8) >> 4) as u8)
        }
    }
}
#[inline(never)]
fn mix<const N: usize, T: Copy + Default>(v: &[T; N]) -> [T; N] {
    let mut out = [T::default(); N];
    let (top, low) = v.split_at(N / 2);
    for ((pair, &a), &b) in out.as_chunks_mut::<2>().0.iter_mut().zip(top).zip(low) {
        *pair = [a, b]
    }
    out
}
fn flip(v: &[i16; 16]) -> [i16; 16] {
    mix(&mix(v))
}
#[inline(never)]
fn change(block: &mut [u8; 16], changes: &[i16; 16]) {
    for (v, change) in block.iter_mut().zip(changes) {
        *v = (i16::from(*v) + change).clamp(0, 255) as u8
    }
}
fn smooth<const N: usize, const AREA: usize>(
    lines: &mut [u8; AREA],
    edge: bool,
    limit: i32,
    f: Strength,
) {
    let [far, before2, before1, before, after, after1, after2, last] = lines.as_chunks_mut::<N>().0
    else {
        return;
    };
    let most = 2 * limit as i16 + 2;
    let (inner, sharp) = if f.inner == 0 {
        (255, -1)
    } else {
        (f.inner as i16, f.sharp as i16)
    };
    let limited = |v: i16| v.clamp(-128, 127);
    let short = |v: i16| v.clamp(0, 255) as u8;
    for i in 0..N {
        let line = [
            far[i], before2[i], before1[i], before[i], after[i], after1[i], after2[i], last[i],
        ];
        let [p, c, b, a, x, y, z, q] = line.map(i16::from);
        let calm = (a - x).abs() * 4 + (b - y).abs() < most;
        let steps = [p - c, c - b, b - a, x - y, y - z, z - q];
        let even = steps.iter().fold(0, |most, v| v.abs().max(most)) <= inner;
        let sharp = (b - a).abs().max((y - x).abs()) > sharp;
        let on = -i16::from(calm & even);
        let sharp = -i16::from(sharp);
        let delta = (x - a) * 3 + (limited(b - y) & if edge { -1 } else { sharp });
        let wide = if edge { on & !sharp } else { 0 };
        let narrow = on & !wide;
        let share = |m: i16| (limited(delta) * m + 63) >> 7 & wide;
        let up = limited(delta + 4) >> 3;
        let half = (up + 1) >> 1 & narrow & !sharp;
        let near = share(27);
        before[i] = short(a + near + (limited(delta + 3) >> 3 & narrow));
        after[i] = short(x - near - (up & narrow));
        before1[i] = short(b + share(18) + half);
        after1[i] = short(y - share(18) - half);
        before2[i] = short(c + share(9));
        after2[i] = short(z - share(9))
    }
}
const SHORT_ROOM: i32 = 19_000;
fn turn_back(v: &[i16; 16], round: i16) -> [i16; 16] {
    let mut out = [0; 16];
    let share = |v: i16, k: i32| (i32::from(v) * k >> 16) as i16;
    for i in 0..4 {
        let [a, b, c, d] = [v[i] + round, v[i + 4], v[i + 8], v[i + 12]];
        let low = share(b, -30068) + b - share(d, 20091) - d;
        let high = share(b, 20091) + b + share(d, -30068) + d;
        out[i] = a + c + high;
        out[i + 4] = a - c + low;
        out[i + 8] = a - c - low;
        out[i + 12] = a + c - high
    }
    out
}
fn colors(luma: &[u8; 8], blue: &[u8; 8], red: &[u8; 8]) -> [[u8; 4]; 8] {
    let share = |v: u8, a: i16, b: u16| i16::from(v) * a + (u16::from(v) * b >> 8) as i16;
    let short = |v: i16| (v >> 6).clamp(0, 255) as u16;
    let mut low = [0; 8];
    let mut high = [0; 8];
    for i in 0..8 {
        let light = share(luma[i], 74, 133);
        let (u, v) = (blue[i], red[i]);
        let r = light - 14234 + share(v, 102, 37);
        let g = light + 8708 - share(u, 25, 19) - share(v, 52, 8);
        let b = (light - 17685 + i16::from(u) * 64).saturating_add(share(u, 65, 26));
        low[i] = short(r) | short(g) << 8;
        high[i] = short(b) | 255 << 8
    }
    let mut out = [[0; 4]; 8];
    for i in 0..8 {
        out[i] = (u32::from(low[i]) | u32::from(high[i]) << 16).to_le_bytes()
    }
    out
}
impl Frame<'_> {
    fn decode(&mut self) -> Option<[Plane; 3]> {
        let cols = self.w.div_ceil(16);
        let rows = self.h.div_ceil(16);
        let mut planes = [16, 8, 8].map(|n| Plane::new(n * cols, n * rows));
        let mut modes = vec![[0; 4]; cols];
        let mut top = vec![[0; 9]; cols];
        let mut filters = Vec::with_capacity(rows * cols);
        let meta = &mut self.header;
        let mask = self.tokens.len() - 1;
        for y in 0..rows {
            let mut left_modes = [0; 4];
            let mut left = [0; 9];
            let r = &mut self.tokens[y & mask];
            for x in 0..cols {
                let segment = self.segment.map_or(0, |p| {
                    if meta.bit(p[0]) {
                        2 + usize::from(meta.bit(p[2]))
                    } else {
                        usize::from(meta.bit(p[1]))
                    }
                });
                let skip = self.skip.is_some_and(|p| meta.bit(p));
                let detailed = !meta.bit(145);
                let mut block = [0; 16];
                if detailed {
                    for (i, m) in block.iter_mut().enumerate() {
                        *m = meta.mode(modes[x][i % 4] * 90 + left_modes[i / 4] * 9);
                        modes[x][i % 4] = *m;
                        left_modes[i / 4] = *m
                    }
                } else {
                    let mode = if meta.bit(156) {
                        if meta.bit(128) { 1 } else { 3 }
                    } else if meta.bit(163) {
                        2
                    } else {
                        0
                    };
                    block[0] = mode;
                    modes[x] = [mode; 4];
                    left_modes = [mode; 4]
                }
                let chroma = if !meta.bit(142) {
                    0
                } else if !meta.bit(114) {
                    2
                } else if meta.bit(183) {
                    1
                } else {
                    3
                };
                if meta.overrun {
                    return None;
                }
                let mut values = [[0i16; 16]; 24];
                let filled = if skip {
                    let n = if detailed { 8 } else { 9 };
                    top[x][..n].fill(0);
                    left[..n].fill(0);
                    0
                } else {
                    let mask = r.coefficients(
                        &self.odds,
                        self.steps[segment],
                        detailed,
                        &mut top[x],
                        &mut left,
                        &mut values,
                    );
                    if r.overrun {
                        return None;
                    }
                    mask
                };
                for (p, plane) in planes.iter_mut().enumerate() {
                    let n = if p == 0 { 16 } else { 8 };
                    let start = plane.at(x * n, y * n);
                    if p != 0 || !detailed {
                        if p == 0 {
                            plane.predict::<16>(start, block[0], y > 0, x > 0)
                        } else {
                            plane.predict::<8>(start, chroma, y > 0, x > 0)
                        }
                    }
                    let stride = n / 4;
                    for k in 0..stride * stride {
                        let place = start + k / stride * 4 * plane.stride + k % stride * 4;
                        if p == 0 && detailed {
                            let last = k % 4 == 3 && y > 0 && x == cols - 1;
                            let right = if k % 4 == 3 {
                                start - plane.stride + if last { 15 } else { 16 }
                            } else {
                                place - plane.stride + 4
                            };
                            plane.detail(place, block[k], right, last)
                        }
                        let idx = [0, 16, 20][p] + k;
                        if filled & (1 << idx) != 0 {
                            plane.add(place, &values[idx])
                        }
                    }
                }
                filters.push((
                    self.filter[segment * 2 + usize::from(detailed)],
                    detailed || filled != 0,
                ))
            }
        }
        for (i, (f, inner)) in filters.into_iter().enumerate() {
            if f.limit == 0 {
                continue;
            }
            let x = i % cols;
            let y = i / cols;
            for (j, p) in planes.iter_mut().enumerate() {
                if j != 0 && self.simple {
                    break;
                }
                let n = if j == 0 { 16 } else { 8 };
                let start = p.at(x * n, y * n);
                for (vertical, outer) in [(false, x > 0), (true, y > 0)] {
                    if j == 0 {
                        p.filter::<16, 128>(start, vertical, outer, inner, f)
                    } else {
                        p.filter::<8, 64>(start, vertical, outer, inner, f)
                    }
                }
            }
        }
        Some(planes)
    }
}
pub(super) fn decode(
    data: &[u8],
    canvas: Option<(usize, usize)>,
    opacity: Option<&[u8]>,
    options: Options,
    alpha: bool,
) -> Option<Image> {
    let mut frame = Frame::new(data, options.source_pixels)?;
    let (w, h) = (frame.w, frame.h);
    if canvas.is_some_and(|c| c != (w, h)) {
        return None;
    }
    let opacity = if let Some(src) = opacity {
        webp::opacity(src, w, h)?
    } else {
        Vec::new()
    };
    let [luma, blue, red] = frame.decode()?;
    let mut sums = Vec::new();
    let mut blues = vec![0; w.next_multiple_of(8)];
    let mut reds = blues.clone();
    Some(Image::render(
        w,
        h,
        options.limits.texture_dimension,
        |y, row| {
            let light = &luma.p[luma.at(0, y)..][..blues.len()];
            blue.chroma(y, w, h, &mut sums, &mut blues);
            red.chroma(y, w, h, &mut sums, &mut reds);
            let lines = light.as_chunks::<8>().0.iter();
            let lines = lines.zip(blues.as_chunks().0).zip(reds.as_chunks().0);
            let pixels = row.as_chunks_mut::<4>().0;
            for (pixels, ((light, blue), red)) in pixels.chunks_mut(8).zip(lines) {
                pixels.copy_from_slice(&colors(light, blue, red)[..pixels.len()])
            }
            if alpha && !opacity.is_empty() {
                for (p, &a) in pixels.iter_mut().zip(&opacity[y * w..]) {
                    *p = webp::fade(u32::from_le_bytes(*p), a.into())
                }
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn random(seed: u64) -> impl FnMut(u64) -> u64 {
        let mut state = seed;
        move |n| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) % n
        }
    }

    fn noisy_plane(random: &mut impl FnMut(u64) -> u64) -> Plane {
        let mut plane = Plane::new(48, 48);
        let (base, spread) = (random(256), 1 << random(9));
        for v in &mut plane.p {
            *v = (base + random(spread)).min(255) as u8
        }
        plane
    }

    #[test]
    fn a_sign_is_read_like_a_bit_with_even_odds() {
        let mut random = random(5);
        for _ in 0..200 {
            let data: Vec<u8> = (0..random(40)).map(|_| random(256) as u8).collect();
            let mut readers = [Reader::new(&data), Reader::new(&data)];
            for value in 0..200 {
                let odds = random(256) as u8;
                let [a, b] = readers.each_mut().map(|r| r.bit(odds));
                assert_eq!(a, b);
                let [plain, quick] = &mut readers;
                let signed = if plain.bit(128) { -value } else { value };
                assert_eq!(quick.signed(value), signed);
                assert_eq!(
                    (plain.value, plain.range, plain.bits, plain.overrun),
                    (quick.value, quick.range, quick.bits, quick.overrun)
                )
            }
        }
    }

    #[test]
    fn short_blocks_match_the_wide_sum() {
        let mut random = random(11);
        let rotate = |[a, b, c, d]: [i64; 4]| {
            let low = ((b * 35468) >> 16) - ((d * 20091) >> 16) - d;
            let high = ((b * 20091) >> 16) + b + ((d * 35468) >> 16);
            [a + c + high, a - c + low, a - c - low, a + c - high]
        };
        for turn in 0..20_000 {
            let mut values = [0i16; 16];
            for _ in 0..random(17) {
                let loudest = [2, 60, 1190, 5000, 32767][turn % 5];
                let value = random(2 * loudest + 1) as i64 - loudest as i64;
                values[random(16) as usize] = value as i16
            }
            if turn % 7 == 0 {
                values = [0; 16];
                let places = [[0, 1, 4, 5], [4, 6, 12, 14], [1, 5, 9, 13]][turn % 3];
                for i in places {
                    let step = [0, 1][random(2) as usize];
                    values[i] = (4750 + step) * if random(2) == 0 { -1 } else { 1 }
                }
            }
            let v = values.map(i64::from);
            let columns: [_; 4] =
                std::array::from_fn(|i| rotate([v[i], v[i + 4], v[i + 8], v[i + 12]]));
            let [a, b, c, d] = columns;
            let mut plane = noisy_plane(&mut random);
            let start = plane.at(8, 8);
            let mut expected = plane.p.clone();
            for y in 0..4 {
                for (x, n) in rotate([a[y] + 4, b[y], c[y], d[y]]).into_iter().enumerate() {
                    let place = &mut expected[start + y * plane.stride + x];
                    *place = (i64::from(*place) + (n >> 3)).clamp(0, 255) as u8
                }
            }
            plane.add(start, &values);
            assert!(plane.p == expected, "{values:?}")
        }
    }

    fn smooth_one(p: &mut [u8], j: usize, step: usize, edge: bool, limit: i32, f: Strength) {
        let limited = |v: i32| v.clamp(-128, 127);
        let line: [i32; 8] = std::array::from_fn(|k| p[j + k * step].into());
        let [_, _, b, a, x, y, _, _] = line;
        let steep = |k: usize| (line[k] - line[k + 1]).abs() > f.inner;
        if (a - x).abs() * 4 + (b - y).abs() >= 2 * limit + 2
            || f.inner != 0 && [0, 1, 2, 4, 5, 6].into_iter().any(steep)
        {
            return;
        }
        let sharp = f.inner == 0 || (b - a).abs() > f.sharp || (y - x).abs() > f.sharp;
        let delta = (x - a) * 3 + if edge || sharp { limited(b - y) } else { 0 };
        let mut put = |k: usize, change| p[j + k * step] = byte(line[k] + change);
        if edge && !sharp {
            for (k, m) in [27, 18, 9].into_iter().enumerate() {
                let change = (limited(delta) * m + 63) >> 7;
                put(3 - k, change);
                put(4 + k, -change)
            }
        } else {
            let after = limited(delta + 4) >> 3;
            put(3, limited(delta + 3) >> 3);
            put(4, -after);
            if !sharp {
                put(2, (after + 1) >> 1);
                put(5, -((after + 1) >> 1))
            }
        }
    }

    #[test]
    fn edges_are_smoothed_like_single_lines() {
        let mut random = random(3);
        for turn in 0..4000 {
            let mut plane = noisy_plane(&mut random);
            let start = plane.at(16, 16);
            let s = plane.stride;
            let f = Strength {
                limit: 1 + random(190) as i32,
                inner: random(64) as i32 * i32::from(random(5) > 0),
                sharp: random(3) as i32,
            };
            let [vertical, outer, inner] = [1, 2, 4].map(|n| turn & n > 0);
            let size = if turn & 8 > 0 { 16 } else { 8 };
            let mut expected = plane.p.clone();
            let (step, along) = if vertical { (s, 1) } else { (1, s) };
            for boundary in (0..size).step_by(4) {
                let edge = boundary == 0;
                if if edge { outer } else { inner } {
                    let limit = f.limit + if edge { 4 } else { 0 };
                    for i in 0..size {
                        let j = start + i * along + boundary * step - 4 * step;
                        smooth_one(&mut expected, j, step, edge, limit, f)
                    }
                }
            }
            if size == 16 {
                plane.filter::<16, 128>(start, vertical, outer, inner, f)
            } else {
                plane.filter::<8, 64>(start, vertical, outer, inner, f)
            }
            assert!(plane.p == expected, "{turn}")
        }
    }

    #[test]
    fn guesses_match_the_rules_for_single_pixels() {
        let mut random = random(17);
        for turn in 0..2000 {
            let mut plane = noisy_plane(&mut random);
            let (start, s) = (plane.at(16, 16), plane.stride);
            let old = plane.p.clone();
            let at = |x: isize, y: isize| {
                let place = start as isize + x + y * s as isize;
                i32::from(old[place as usize])
            };
            let (mode, top, left) = (turn % 4, turn & 4 > 0, turn & 8 > 0);
            let n = if turn & 16 > 0 { 16 } else { 8 };
            let mut sides: Vec<i32> = Vec::new();
            if top {
                sides.extend((0..n).map(|x| at(x, -1)))
            }
            if left {
                sides.extend((0..n).map(|y| at(-1, y)))
            }
            let count = sides.len() as i32;
            let middle = if count > 0 {
                (sides.iter().sum::<i32>() + count / 2) / count
            } else {
                128
            };
            if n == 16 {
                plane.predict::<16>(start, mode, top, left)
            } else {
                plane.predict::<8>(start, mode, top, left)
            }
            let new = |x: isize, y: isize| {
                i32::from(plane.p[(start as isize + x + y * s as isize) as usize])
            };
            for (y, x) in (0..n).flat_map(|y| (0..n).map(move |x| (y, x))) {
                let expected = match mode {
                    0 => middle,
                    1 => (at(x, -1) + at(-1, y) - at(-1, -1)).clamp(0, 255),
                    2 => at(x, -1),
                    _ => at(-1, y),
                };
                assert_eq!(new(x, y), expected, "{mode} at {x}, {y}")
            }
        }
    }

    #[test]
    fn lines_of_colors_match_single_pixels() {
        let mut random = random(23);
        let share = |v: i32, a: i32, b: i32| v * a + ((v * b) >> 8);
        for (w, h) in [(1, 1), (2, 3), (3, 2), (9, 7), (16, 16), (31, 5), (48, 48)] {
            let plane = noisy_plane(&mut random);
            let mut sums = Vec::new();
            let mut line = vec![0; w + w % 2];
            for y in 0..h {
                plane.chroma(y, w, h, &mut sums, &mut line);
                for x in 0..w {
                    let next = |v: usize, n: usize| {
                        if v % 2 == 0 {
                            (v / 2).saturating_sub(1)
                        } else {
                            (v / 2 + 1).min((n - 1) / 2)
                        }
                    };
                    let get = |i, j| i32::from(plane.p[plane.at(i, j)]);
                    let (c, d) = (next(x, w), next(y, h));
                    let near = get(x / 2, y / 2) * 9 + get(x / 2, d) * 3;
                    let value = (near + get(c, y / 2) * 3 + get(c, d) + 8) >> 4;
                    assert_eq!(i32::from(line[x]), value, "{w} {h} at {x}, {y}")
                }
            }
        }
        for light in [0, 1, 15, 16, 77, 128, 200, 235, 254, 255] {
            for blue in 0..=255u8 {
                let reds: Vec<u8> = (0..=255).collect();
                for red in reds.as_chunks::<8>().0 {
                    let pixels = colors(&[light; 8], &[blue; 8], red);
                    for (pixel, &red) in pixels.iter().zip(red) {
                        let light = share(light.into(), 74, 133);
                        let (u, v) = (i32::from(blue), i32::from(red));
                        let plain = [
                            light + share(v, 102, 37) - 14234,
                            light - share(u, 25, 19) - share(v, 52, 8) + 8708,
                            light + share(u, 129, 26) - 17685,
                            255 << 6,
                        ];
                        assert_eq!(*pixel, plain.map(|v| byte(v >> 6)))
                    }
                }
            }
        }
    }
}
