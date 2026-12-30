use loom_spelling::Dictionary;

pub fn dictionary(affixes: &str, words: &str) -> Dictionary {
    Dictionary::read(affixes.as_bytes(), words.as_bytes()).expect("valid dictionary")
}

pub fn english() -> Dictionary {
    dictionary(
        "SET UTF-8\n\
         TRY esianrtolcdugmphbyfvkwz'\n\
         NOSUGGEST !\n\
         KEEPCASE K\n\
         FORBIDDENWORD F\n\
         ICONV 1\n\
         ICONV ’ '\n\
         REP 3\n\
         REP f ph\n\
         REP ^alot$ a_lot\n\
         REP shun$ tion\n\
         KEY qwertyuiop|asdfghjkl|zxcvbnm\n\
         MAP 1\n\
         MAP aá\n\
         \n\
         PFX U Y 1\n\
         PFX U 0 un .\n\
         \n\
         SFX S Y 4\n\
         SFX S y ies [^aeiou]y\n\
         SFX S 0 s [aeiou]y\n\
         SFX S 0 es [sxzh]\n\
         SFX S 0 s [^sxzhy]\n\
         \n\
         SFX D Y 3\n\
         SFX D 0 d e\n\
         SFX D y ied [^aeiou]y\n\
         SFX D 0 ed [^ey]\n\
         \n\
         SFX M N 1\n\
         SFX M 0 's .\n",
        "17\n\
         a\n\
         lot\n\
         hello\n\
         world/SM\n\
         station/SM\n\
         phone/SDM\n\
         tie/USD\n\
         party/SM\n\
         box/SD\n\
         London/M\n\
         NASA/M\n\
         OpenOffice/M\n\
         kPa/K\n\
         damn/!\n\
         undoubted/F\n\
         doubt/USD\n\
         café\n",
    )
}

pub fn russian() -> Dictionary {
    dictionary(
        "SET UTF-8\n\
         TRY оаитенрсвйлпкьыяудмзшбчгщюжцёхфэъ\n\
         \n\
         SFX A Y 5\n\
         SFX A а ы а\n\
         SFX A а е а\n\
         SFX A а у а\n\
         SFX A а ой а\n\
         SFX A а 0 [^к]а\n\
         \n\
         SFX V Y 4\n\
         SFX V ть л [аеиоуыюя]ть\n\
         SFX V ть ла [аеиоуыюя]ть\n\
         SFX V ть ю [ая]ть\n\
         SFX V ть ет [ая]ть\n",
        "10\n\
         машина/A\n\
         лампа/A\n\
         Москва/A\n\
         делать/V\n\
         гулять/V\n\
         привет\n\
         кто\n\
         то\n\
         либо\n\
         по-русски\n",
    )
}
