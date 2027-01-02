import colorsys
from functools import lru_cache

CYAN, SKY, MINT, GOLD, RED, LILAC, PINK = '4ce2f5', '72afff', '54ebb0', 'ffca60', 'ff7365', 'b598ff', 'ff89c5'
ORANGE, LIME, STEEL = 'ff9f4a', 'b7e35a', 'a9b8cc'

PLACES = {
    'folder': (CYAN, '>_', ('>_',), 'inode-directory directory folder-new folder-closed system-file-manager'),
    'folder-open': (CYAN, '../', ('../',), 'folder-visiting folder-drag-accept folder-open-recent'),
    'user-home': (GOLD, '~/', ('  /\\  ', ' /##\\ ', ' |[]| '), 'folder-home home start-here'),
    'folder-download': (MINT, 'v', ('  ||  ', ' \\||/ ', ' _\\/_ '), 'folder-downloads user-download'),
    'folder-documents': (SKY, '==', ('======', '====  ', '===== '), 'folder-document user-documents folder-text'),
    'folder-pictures': (PINK, '/^', ('    (*)', ' /\\    ', '/##\\/\\ '), 'folder-images folder-photos folder-image user-pictures'),
    'folder-videos': (LILAC, '|>', ('|\\  ', '|#> ', '|/  '), 'folder-video folder-movies user-videos'),
    'folder-music': (MINT, '(~', (' |==|', ' |  |', '()  ()'), 'folder-sound user-music'),
    'folder-publicshare': (SKY, '@', ('  o  ', ' /|\\ ', 'o o o'), 'folder-public folder-shared folder-share folder-network'),
    'folder-templates': (GOLD, '{}', ('{ ## }',), 'folder-template'),
    'folder-development': (LIME, '</>', ('</>',), 'folder-code folder-script folder-build folder-projects'),
    'folder-git': (ORANGE, 'o-o', ('o--o--o', ' \\--o  '), 'folder-github folder-gitlab folder-vcs'),
    'folder-games': (RED, '+:', (' .----. ', '(+  ::)', ' `-  -` '), 'folder-game applications-games'),
    'folder-cloud': (SKY, '()', ('  .--.  ', ' (    )_', '(______)'), 'folder-remote folder-onedrive folder-dropbox folder-google-drive'),
    'folder-mail': (CYAN, '[v]', ('+----+', '|\\__/|', '+----+'), 'folder-important mail-folder-inbox folder-mail-open'),
    'folder-temp': (STEEL, '~', (' \\##/ ', '  ::  ', ' /..\\ '), 'folder-tmp folder-log'),
    'folder-root': (RED, '/', ('  /', ' / ', '/  '), 'folder-red folder-system'),
    'user-desktop': (CYAN, '[]', ('[====]', '[ >_ ]', '  ==  '), 'folder-desktop desktop'),
    'user-trash': (RED, 'XX', (' ____ ', ' |||| ', ' \\__/ '), 'trash-empty'),
    'user-trash-full': (RED, 'XX', (' *%#* ', ' |##| ', ' \\__/ '), 'trash-full'),
    'folder-locked': (RED, '##', (' /--\\ ', '[####]', '[####]'), 'folder-encrypted folder-private folder-locked-open'),
    'folder-favorites': (GOLD, '*', ('  *  ', '**#**', ' * * '), 'folder-bookmark user-bookmarks starred favorites'),
    'folder-recent': (LILAC, ':', (' .|. ', '( L )', " '-' "), 'document-open-recent user-recent'),
    'drive-harddisk': (SKY, 'HD', ('.------.', '| ==== |', '|___ o:|'),
                       'drive-harddisk-solidstate computer system-filemanager drive-harddisk-root'),
    'media-flash': (MINT, 'USB', (' [::] ', '|####|', '|####|'),
                    'drive-removable-media drive-removable-media-usb media-removable drive-harddisk-usb media-flash-sd-mmc media-flash-usb'),
    'network-workgroup': (CYAN, '://', ('[=]-[=]', '   |   ', '  [=]  '), 'network-server network-wired network'),
}

FILES = {
    'unknown': (STEEL, '???', ('  __ ', '   _)', '  o  '),
                'application-octet-stream application-x-generic application-unknown gnome-fs-regular text-x-generic-template'),
    'inode-x-empty': (STEEL, 'NIL', ('.     .', '       ', '.     .'), 'empty application-x-zerosize'),
    'text-x-generic': (CYAN, 'TXT', ('=======', '=====  ', '====== '), 'text-plain text-directory'),
    'text-x-log': (STEEL, 'LOG', ('01 > ok', '02 > ok', '03 > !!'), ''),
    'text-markdown': (SKY, 'MD', ('# ==== ', '* === ', '* ===== '), 'text-x-markdown text-x-rst'),
    'text-x-readme': (GOLD, 'READ', (' (i) ', '=====', '==== '), 'text-x-authors text-x-install text-x-changelog'),
    'text-x-copying': (LIME, 'LIC', ('.-----.', '| (c) |', "'-----'"), 'text-x-license'),
    'text-x-script': (MINT, 'SH', ('$ ls  ', '> ok  ', '$ _   '), 'application-x-shellscript text-x-shellscript text-x-command application-x-csh application-x-fishscript'),
    'application-x-bat': (STEEL, 'BAT', ('C:\\> ', 'echo ', 'C:\\>_'), 'application-x-msdos-program text-x-msdos-batch'),
    'application-x-powershell': (SKY, 'PS1', ('PS> $x ', 'PS> _  '), 'text-x-powershell'),
    'text-x-source': (MINT, 'SRC', ('{     ', ' </>  ', '}     '), ''),
    'text-x-csrc': (SKY, 'C', ('int *p;', ' p = &x', '}      '), ''),
    'text-x-c++src': (SKY, 'C++', ('std::  ', ' a << b', '};     '), 'text-x-c++'),
    'text-x-chdr': (LILAC, 'H', ('#ifndef', '#define', '#endif '), 'text-x-c++hdr text-x-objchdr'),
    'text-x-csharp': (LILAC, 'C#', ('using _', ' var x;', '}      '), 'text-x-vb'),
    'text-x-python': (GOLD, 'PY', (' /""\\__ ', ' \\__ o<~', ' ~~~\\_/ '), 'text-x-python3 text-x-python2'),
    'application-x-python-code': (STEEL, 'PYC', (' /""\\__ ', ' \\0110< ', ' ~~~\\_/ '), 'application-x-python-bytecode'),
    'application-x-ipynb+json': (ORANGE, 'NB', ('In [1]:', ' _/\\/\\ ', 'Out [1]'), ''),
    'application-javascript': (GOLD, 'JS', ('() => {', '  go() ', '}      '), 'text-javascript application-x-javascript application-ecmascript application-node text-x-coffeescript application-vnd.coffeescript'),
    'text-x-typescript': (SKY, 'TS', ('x: <T> ', '  => T;', '}      '), 'application-typescript text-vnd.trolltech.linguist application-x-linguist'),
    'text-x-jsx': (CYAN, 'JSX', ('  .-.  ', ' <(o)> ', "  '-'  "), 'text-jsx'),
    'text-x-tsx': (CYAN, 'TSX', ('  .-.  ', ' <(T)> ', "  '-'  "), 'application-x-tiled-tsx text-tsx'),
    'text-x-vue': (MINT, 'VUE', ('\\\\   //', ' \\\\ // ', '  \\V/  '), 'text-x-svelte'),
    'text-html': (RED, 'HTML', ('<body>', ' <h1/>', '</   >'), 'application-xhtml+xml'),
    'text-css': (SKY, 'CSS', ('.a {   ', ' #ff8ac', '}      '), ''),
    'text-x-scss': (PINK, 'SCSS', ('$a: 4px', ' &:on {', '}      '), 'text-x-sass text-x-less'),
    'application-json': (GOLD, '{:}', ('{ "a": ', '  [1,2]', '}      '), 'application-ld+json application-schema+json application-geo+json text-x-jsonl application-x-sourcemap'),
    'application-xml': (MINT, 'XML', ('<a>    ', ' <b x=""', '</a>   '), 'text-xml application-xslt+xml application-xml-dtd'),
    'text-x-java': (ORANGE, 'JAVA', ('  ) ) )', ' |####|)', ' \\____/ '), 'text-x-java-source'),
    'application-java-archive': (ORANGE, 'JAR', (' ______ ', ' )====( ', ' |####| '), 'application-x-java-archive application-x-java application-x-java-class'),
    'text-x-kotlin': (LILAC, 'KT', ('|  / ', '| <  ', '|  \\ '), ''),
    'text-rust': (ORANGE, 'RS', (' ,#^#, ', '<# R #>', " '#_#' "), 'text-x-rust'),
    'text-x-go': (CYAN, 'GO', (' (\\_/) ', ' (O.O) ', ' (> <) '), ''),
    'text-x-lua': (SKY, 'LUA', ('  .--. o', ' (    ) ', "  '--'  "), ''),
    'application-x-ruby': (RED, 'RB', (' /^^^^\\ ', ' \\\\  // ', '   \\/   '), 'text-x-ruby'),
    'application-x-php': (LILAC, 'PHP', ('<?     ', ' $x->y ', '     ?>'), 'text-x-php'),
    'application-x-perl': (SKY, 'PL', ('$_ =~  ', ' s/a/b/', '@{$x}  '), 'text-x-perl'),
    'text-x-swift': (ORANGE, 'SWFT', ('\\\\   \\ ', ' \\\\###)', '  ---\\ '), ''),
    'application-vnd.dart': (CYAN, 'DART', ('  /\\__ ', ' /  \\ |', ' \\__/\\|'), 'text-x-dart'),
    'text-x-zig': (GOLD, 'ZIG', ('=====/', '   // ', ' /====='), ''),
    'text-x-nix': (SKY, 'NIX', (' \\ | / ', ' --*-- ', ' / | \\ '), ''),
    'text-x-haskell': (LILAC, 'HS', ('\\\\ \\\\  ', ' >> \\\\=', '// //\\\\ '), 'text-x-ocaml text-x-scala text-x-erlang text-x-elixir text-x-clojure'),
    'text-x-r': (SKY, 'R', ('x <- c(', ' ./\\.  ', '/    \\_'), 'text-x-matlab text-x-julia text-x-octave'),
    'text-x-fortran': (LILAC, 'F90', ('DO i=1 ', '  a(i) ', 'END DO '), 'text-x-pascal text-x-cobol text-x-ada'),
    'text-x-asm': (STEEL, 'ASM', ('mov ax,1', 'int 0x80', 'ret     '), 'text-x-assembly'),
    'application-wasm': (LILAC, 'WASM', ('[ W A ]', '[ 0 1 ]', "'--^--'"), ''),
    'text-x-glsl': (PINK, 'GLSL', (' .:+*# ', '.:+*#% ', ' .:+*# '), 'text-x-shader'),
    'text-x-qml': (MINT, 'QML', ('Item { ', ' id: a ', '}      '), ''),
    'text-x-makefile': (ORANGE, 'MAKE', (' [===]  ', '   ||   ', '   ||   '), 'text-x-cmake text-x-meson application-x-gyp'),
    'text-x-dockerfile': (SKY, 'DOCK', ('  [][]  ', ' [][][] ', '\\_____/~'), 'application-x-dockerfile'),
    'text-x-patch': (MINT, 'DIFF', ('+ =====', '- ===  ', '+ ==== '), 'text-x-diff'),
    'text-x-git': (ORANGE, 'GIT', ('o--o--o', ' \\   / ', '  o-o  '), 'text-x-gitignore application-x-git'),
    'text-x-env': (LIME, 'ENV', ('KEY=***', 'URL=***', 'PIN=***'), ''),
    'text-x-lock': (STEEL, 'LOCK', ('  /-\\  ', ' [###] ', ' [###] '), ''),
    'text-x-config': (CYAN, 'CFG', ('--o----', '-----o-', '---o---'), 'text-x-ini application-x-wine-extension-ini text-x-systemd-unit text-x-dbus-service text-x-properties'),
    'application-toml': (ORANGE, 'TOML', ('[main] ', 'a = 1  ', 'b = "x"'), ''),
    'application-yaml': (LILAC, 'YML', ('a:     ', '  - b  ', '  - c  '), 'text-yaml application-x-yaml text-x-yaml'),
    'text-x-ms-regedit': (SKY, 'REG', ('[-]HKLM', ' |-[+] ', " '-ab= "), ''),
    'application-x-ms-evtx': (RED, 'EVTX', ('(i) ===', '/!\\ ===', '(x) ==='), 'application-x-ms-event-log'),
    'application-x-registry-hive': (GOLD, 'HIVE', ('  /\\/\\  ', ' |  |  |', '  \\/\\/  '), ''),
    'text-x-tex': (MINT, 'TEX', (' a  __ ', '--=\\/2 ', ' b     '), 'text-x-bibtex application-x-latex text-x-texinfo'),
    'application-sql': (LILAC, 'SQL', ('SELECT ', ' * FROM', 'WHERE _'), 'text-x-sql'),
    'application-x-sqlite3': (LILAC, 'DB', (' (====) ', ' |====| ', ' (====) '), 'application-vnd.sqlite3 application-vnd.apache.parquet application-x-trash-db application-vnd.ms-access'),
    'text-csv': (MINT, 'CSV', ('a, b, c', '1, 2, 3', '4, 5, 6'), 'text-tab-separated-values'),
    'text-x-mql5': (MINT, 'MQ5', ('  | #  |', '# # | # ', '| | # | '), 'text-x-mql4'),
    'text-x-mql-header': (LILAC, 'MQH', ('#import ', ' | # |  ', ' # | #  '), ''),
    'application-x-mt5-program': (GOLD, 'EX5', (' [o_o]  ', '/|###|\\ ', '  d b   '), ''),
    'application-x-mt5-chart': (SKY, 'CHR', ('    /\\ /', ' /\\/  V ', '/_______'), ''),
    'application-x-mt5-settings': (CYAN, 'SET', ('--o--- 1', '----o- 4', '-o---- 0'), ''),
    'application-x-mt5-template': (PINK, 'TPL', ('+--+--+', '|/\\|::|', '+--+--+'), 'text-x-template'),
    'application-x-safetensors': (PINK, 'TENS', ('o\\ /o  ', 'o-X-o>o', 'o/ \\o  '), ''),
    'application-x-gguf': (GOLD, 'GGUF', ('o\\ /o  ', 'o-X-o>o', 'o/ \\o  '), 'application-x-onnx application-x-ggml'),
    'application-x-numpy': (SKY, 'NPY', ('[1 0 0]', '[0 1 0]', '[0 0 1]'), 'application-x-pickle application-x-hdf application-fits'),
    'application-vnd.tcpdump.pcap': (SKY, 'PCAP', ('    /|  ', '   / |  ', '~~/~~|~~'), 'application-x-pcapng'),
    'application-pdf': (RED, 'PDF', ('Aa ====', '=======', '=====  '), 'application-postscript image-x-eps application-illustrator'),
    'application-epub+zip': (GOLD, 'BOOK', (' ___ ___ ', '|== | ==|', '|___|___|'), 'application-x-mobipocket-ebook application-vnd.amazon.mobi8-ebook application-x-fictionbook+xml application-x-cbr application-x-cbz application-vnd.comicbook+zip'),
    'x-office-document': (SKY, 'DOC', ('W =====', '=======', '====   '), 'application-msword application-rtf text-rtf application-vnd.oasis.opendocument.text application-vnd.openxmlformats-officedocument.wordprocessingml.document'),
    'x-office-spreadsheet': (MINT, 'XLS', ('+--+--+', '|12|34|', '+--+--+'), 'application-vnd.ms-excel application-vnd.oasis.opendocument.spreadsheet application-vnd.openxmlformats-officedocument.spreadsheetml.sheet'),
    'x-office-presentation': (ORANGE, 'PPT', ('|     # ', '|  #  # ', '|__#__#_'), 'application-vnd.ms-powerpoint application-vnd.oasis.opendocument.presentation application-vnd.openxmlformats-officedocument.presentationml.presentation'),
    'x-office-calendar': (GOLD, 'DAY', (' _|___|_ ', '| : : : |', '|_:_#_:_|'), 'text-calendar'),
    'x-office-address-book': (CYAN, 'CARD', ('  (_)  ', ' /###\\ '), 'text-vcard text-x-vcard'),
    'message-rfc822': (CYAN, 'MAIL', ('+-----+', '|\\ _ /|', '+--V--+'), 'application-mbox application-vnd.ms-outlook'),
    'application-x-drawio': (ORANGE, 'DRAW', ('[a]--. ', '     | ', ' <b>-+ '), 'application-vnd.visio x-office-drawing application-vnd.oasis.opendocument.graphics'),
    'image-x-generic': (PINK, 'IMG', ('    (*)', ' /\\    ', '/##\\/\\_'), 'image-tiff image-bmp image-heif image-avif image-jxl image-jp2 image-vnd.djvu'),
    'image-jpeg': (PINK, 'JPG', ('    (*)', ' /\\    ', '/##\\/\\_'), 'image-jpg'),
    'image-png': (PINK, 'PNG', (' .:#:. ', ':#(*)#:', ' ":#:" '), 'image-apng'),
    'image-gif': (PINK, 'GIF', ('[o][o][o', ' \\ ~~ / ', 'o][o][o]'), ''),
    'image-svg+xml': (ORANGE, 'SVG', ('[]--.   ', '     \\  ', "      []"), 'image-svg+xml-compressed'),
    'image-webp': (PINK, 'WEBP', ('    (*)', ' /\\    ', '/##\\/\\_'), ''),
    'image-vnd.microsoft.icon': (SKY, 'ICO', ('[#] [+]', '[~] [*]'), 'image-x-icon image-x-icns image-x-win-bitmap'),
    'image-vnd.adobe.photoshop': (SKY, 'PSD', (' /====/ ', '/====/ /', "'----'/ "), 'image-x-xcf application-x-krita image-x-compressed-xcf image-openraster'),
    'image-x-dcraw': (GOLD, 'RAW', (' __[]__ ', '|  ()  |', '|__()__|'), 'image-x-adobe-dng image-x-panasonic-rw image-x-canon-cr2 image-x-nikon-nef image-x-sony-arw'),
    'application-x-blender': (ORANGE, 'BLND', (' \\___   ', '==-(O)\\ ', '   \\_/  '), ''),
    'model-x-generic': (LILAC, '3D', ('  /---/|', ' /---/ |', ' |___|/ '), 'model-stl model-obj model-3mf model-gltf+json model-gltf-binary image-vnd.dxf application-sla'),
    'audio-x-generic': (MINT, 'SND', ('   |\\  ', '   |   ', ' (#)   '), 'audio-mp4 audio-aac audio-x-aiff audio-x-ms-wma'),
    'audio-mpeg': (MINT, 'MP3', ('  |===| ', '  |   | ', '(#) (#) '), 'audio-mp3'),
    'audio-x-wav': (MINT, 'WAV', ('  |  |   ', '.:|#:|:. ', '  |  |   '), 'audio-wav audio-vnd.wave'),
    'audio-flac': (CYAN, 'FLAC', (' |  | |  ', '|||#||#|:', ' |  | |  '), 'audio-x-flac'),
    'audio-ogg': (ORANGE, 'OGG', ('  .:|:.  ', '.:|###|:.', "  ':|:'  "), 'application-ogg audio-x-vorbis+ogg audio-x-opus+ogg'),
    'audio-midi': (LILAC, 'MIDI', ('| # # | #', '| # # | #', '|_|_|_|_|'), 'audio-x-midi'),
    'audio-x-mpegurl': (SKY, 'LIST', ('> =====', '  =====', '  ===  '), 'audio-x-scpls application-vnd.apple.mpegurl'),
    'video-x-generic': (LILAC, 'VID', (' |\\   ', ' |##> ', ' |/   '), 'video-mpeg video-vnd.avi video-x-msvideo video-quicktime video-x-flv video-x-ms-wmv video-mp2t'),
    'video-mp4': (LILAC, 'MP4', ('o |\\   o', 'o |##> o', 'o |/   o'), ''),
    'video-x-matroska': (LILAC, 'MKV', ('[=======', '[ |##> =', '[======='), 'video-matroska video-x-matroska-3d'),
    'video-webm': (LILAC, 'WEBM', ('( |\\   )', '( |##> )', '( |/   )'), ''),
    'application-x-subrip': (CYAN, 'SUB', ('.------.', '| === _|', "'--v---'"), 'text-x-ssa text-vtt text-x-microdvd'),
    'font-x-generic': (GOLD, 'FONT', ('  /\\    ', ' /__\\ a ', '/    \\  '), 'application-x-font-ttf application-x-font-otf font-ttf font-otf font-woff font-woff2 application-vnd.ms-opentype application-font-woff'),
    'application-zip': (GOLD, 'ZIP', ('  =[]   ', '   []=  ', '  =[]   '), 'package-x-generic application-x-zip application-x-compress'),
    'application-x-7z-compressed': (LIME, '7Z', ('>>[##]<<', '>>[##]<<'), ''),
    'application-vnd.rar': (LILAC, 'RAR', (' |==|==|', ' |==|==|', ' |__|__|'), 'application-x-rar application-x-rar-compressed'),
    'application-x-compressed-tar': (ORANGE, 'TAR', (' .----. ', ' )====( ', " '----' "), 'application-x-tar application-gzip application-x-gzip application-x-xz application-zstd application-x-bzip application-x-bzip2 application-x-lzma application-x-lz4 application-x-brotli application-x-xz-compressed-tar application-x-bzip-compressed-tar application-x-zstd-compressed-tar application-x-bzip2-compressed-tar'),
    'application-x-package': (RED, 'PKG', ('  /---/|', ' |-#-| |', ' |___|/ '), 'application-vnd.flatpak application-vnd.snap application-x-alpm-package'),
    'application-vnd.debian.binary-package': (RED, 'DEB', ('  .--.  ', ' ( (@ ) ', "  '-.   "), 'application-x-deb'),
    'application-x-rpm': (RED, 'RPM', (' ___    ', '|  _)_  ', '|_(___) '), 'application-x-source-rpm'),
    'application-vnd.android.package-archive': (LIME, 'APK', ('  \\ _ / ', '  (o o) ', ' [#####]'), ''),
    'application-x-ms-dos-executable': (SKY, 'EXE', ('[#|##]', '[-+--]', '[#|##]'), 'application-x-msdownload application-vnd.microsoft.portable-executable application-x-msi application-x-ms-shortcut'),
    'application-x-executable': (MINT, 'BIN', ('01 7f  ', ' E L F ', '00 2a  '), 'application-x-object application-x-core application-vnd.appimage application-x-pie-executable'),
    'application-x-sharedlib': (STEEL, 'LIB', (' ,#, _  ', '<#O#(o) ', " '#' ^  "), 'application-x-archive application-x-shared-library-la'),
    'application-x-desktop': (CYAN, 'APP', ('[##][::]', '[::][##]'), 'application-x-theme'),
    'application-x-cd-image': (LILAC, 'ISO', ('  .---.  ', ' ( (o) ) ', "  '---'  "), 'media-optical application-x-iso9660-image application-vnd.efi.iso application-vnd.efi.img application-x-raw-disk-image'),
    'application-x-virtualbox-vdi': (SKY, 'VM', ('.------.', '|[|  |]|', "'--__--'"), 'application-x-vdi-disk application-x-qemu-disk application-x-vmdk-disk application-x-vhd-disk application-x-vhdx-disk application-x-virtualbox-vbox'),
    'application-x-bittorrent': (MINT, 'TORR', ('|#| |#|', '| |_| |', ' \\___/ '), ''),
    'application-x-partial-download': (GOLD, 'PART', ('[####..]', '   ||   ', '   \\/   '), ''),
    'application-x-trash': (STEEL, 'BAK', ('  .--.  ', ' <-  |  ', "   '-'  "), 'application-x-backup'),
    'application-pgp-encrypted': (GOLD, 'KEY', (' .-.      ', '(   )=+=+ ', " '-'   "), 'application-pgp-keys application-pgp application-x-pem-key application-pkcs12'),
    'application-pkix-cert': (LIME, 'CERT', ('=====  ', '=== (*)', '==  /|\\'), 'application-x-x509-ca-cert application-pkcs7-mime application-pkcs10 application-pgp-signature'),
    'application-x-keepass2': (MINT, 'PASS', ('  /-\\  ', ' [***] ', ' [***] '), 'application-x-keepass'),
    'inode-symlink': (CYAN, 'LINK', ('   __\\ ', '  /  / ', '  |    '), 'emblem-symbolic-link application-x-mswinurl'),
}
MENU = 'application-menu'
ART = {**PLACES, **FILES, MENU: (STEEL, '===', ('===',), '')}


def rgb(colour):
    return tuple(bytes.fromhex(colour))


def blend(a, b, k):
    return tuple(round(x * (1 - k) + y * k) for x, y in zip(a, b))


def luminance(colour):
    return sum(k * ((v / 255 / 12.92) if v <= 10 else ((v / 255 + .055) / 1.055) ** 2.4)
               for k, v in zip((.2126, .7152, .0722), colour))


def contrast(a, b):
    a, b = sorted((luminance(a), luminance(b)))
    return (b + .05) / (a + .05)


@lru_cache(maxsize=64)
def inks(colour, light):
    """The ground, the lines, the picture and the words on the label."""
    tone = rgb(colour)
    if not light:
        ground = blend((12, 17, 28), tone, .05)
        return ground, tone, blend(tone, (255, 255, 255), .45), (8, 12, 20)
    ground = blend((255, 255, 255), tone, .07)
    hue, level, strength = colorsys.rgb_to_hls(*(v / 255 for v in tone))
    while contrast(tone, ground) < 5:
        level -= .01
        tone = tuple(round(v * 255) for v in colorsys.hls_to_rgb(hue, level, strength * .92))
    return ground, tone, tuple(round(v * .72) for v in tone), (255, 255, 255)


def fill(c, colour, *points):
    c.set_source_rgb(*(v / 255 for v in colour))
    c.new_path()
    for point in points:
        c.line_to(*point)
    c.close_path()
    c.fill()


def write(c, text, x, y, cell, colour, heavy=.05):
    """One row of characters in cells this wide, a little heavier than the font has them."""
    assert all(32 <= ord(s) <= 126 for s in text)
    c.set_font_size(cell * 1.661)
    c.set_source_rgb(*(v / 255 for v in colour))
    c.set_line_width(cell * heavy)
    for i, sign in enumerate(text):
        if sign != ' ':
            c.move_to(x + i * cell, y)
            c.text_path(sign)
            c.fill_preserve()
            c.stroke()


def picture(c, rows, box, colour, most):
    x, y, w, h = box
    wide = max(map(len, rows))
    cell = min(w / wide, h / len(rows) / 1.5, most)
    top = y + (h - len(rows) * cell * 1.5) / 2
    for n, row in enumerate(rows):
        write(c, row, x + (w - wide * cell) / 2, top + (n + .78) * cell * 1.5, cell, colour, .09)


def sheet(size):
    import cairo
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    c = cairo.Context(surface)
    options = cairo.FontOptions()
    options.set_hint_style(cairo.HINT_STYLE_NONE)
    options.set_hint_metrics(cairo.HINT_METRICS_OFF)
    options.set_antialias(cairo.ANTIALIAS_GRAY)
    c.set_font_options(options)
    c.select_font_face('DejaVu Sans Mono', cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
    return surface, c


def dots(c, text, x, y, colour):
    """Letters of three by five pixels, for the smallest icons."""
    from glyphs import TYPE
    c.set_source_rgb(*(v / 255 for v in colour))
    for i, sign in enumerate(text.upper()):
        for j, row in enumerate(TINY.get(sign) or TYPE.get(sign, '61202')):
            for k in range(3):
                if int(row) & (4 >> k):
                    c.rectangle(x + i * 4 + k, y + j, 1, 1)
    c.fill()


TINY = {'0': '75557', '1': '26227', '2': '71747', '3': '71717', '4': '55711', '5': '74717', '7': '71122', '9': '75717',
        '+': '02720', 'N': '65555', 'M': '57755', 'Q': '75573', 'G': '74557', 'S': '74717', 'J': '11157', 'O': '75557'}


def edge(c, sign, x, y, step, count, cell, colour, down=False):
    for n in range(count):
        write(c, sign, x + (0 if down else n * step), y + (n * step if down else 0), cell, colour, .08)


def small(name, size, light):
    colour, word, _, _ = ART[name]
    ground, line, _, words = inks(colour, light)
    surface, c = sheet(size)
    smooth = c.get_antialias()
    c.set_antialias(type(smooth).NONE)
    s = size
    if name in PLACES:
        top, left, right, low = s // 8, 0 if s < 22 else 1, s if s < 22 else s - 1, s - s // 8
        tab = s * 7 // 16
        fill(c, line, (left, top), (left + tab, top), (left + tab, top + 2), (right, top + 2), (right, low), (left, low))
        fill(c, ground, (left + 1, top + 4), (right - 1, top + 4), (right - 1, low - 1), (left + 1, low - 1))
        if s < 32:
            text = word[:(right - left - 2) // 4]
            dots(c, text, (s - len(text) * 4 + 1) // 2, top + 4 + (low - top - 5 - 5) // 2, line)
        else:
            c.set_antialias(smooth)
            picture(c, (word,), (left + 2, top + 4, right - left - 4, low - top - 5), line, 7)
        return surface
    left, right, fold = s // 8, s - s // 8, s // 4
    fill(c, line, (left, 0), (right - fold, 0), (right, fold), (right, s), (left, s))
    fill(c, ground, (left + 1, 1), (right - fold, 1), (right - 1, fold), (right - 1, s - 1), (left + 1, s - 1))
    fill(c, line, (right - fold - 1, 0), (right - fold, 0), (right - fold, fold), (right, fold), (right, fold + 1), (right - fold - 1, fold + 1))
    if s < 32:
        text = word[:(s - 1) // 4]
        high, low = 7, s - (2 if s < 22 else 3)
        fill(c, line, (0, low - high), (s, low - high), (s, low), (0, low))
        dots(c, text, (s - len(text) * 4 + 1) // 2, low - high + 1, words)
        for n in range(1 if s < 22 else 2):
            y = 3 + n * 3
            fill(c, line, (left + 2, y), (right - fold - 2, y), (right - fold - 2, y + 1), (left + 2, y + 1))
        return surface
    fill(c, line, (0, 15), (32, 15), (32, 28), (0, 28))
    c.set_antialias(smooth)
    cell = min(28 / len(word), 7)
    write(c, word, 16 - len(word) * cell / 2, 21.5 + cell * .605, cell, words, 0)
    for y in (4, 8, 11):
        write(c, '---' if y == 4 else '-----', left + 3, y + 2, 3.2, line)
    return surface


def menu(size, light):
    surface, c = sheet(size)
    c.scale(size / 24, size / 24)
    for y in (6, 11, 16):
        write(c, '____', 3, y, 4.5, (27, 36, 51) if light else (242, 247, 255))
    return surface


def draw(name, size, light=False):
    if name == MENU:
        return menu(size, light)
    if size < 40:
        return small(name, size, light)
    colour, word, rows, _ = ART[name]
    ground, line, ink, words = inks(colour, light)
    surface, c = sheet(size)
    c.scale(size / 64, size / 64)
    faint = blend(ground, line, .30)
    if name in PLACES:
        fill(c, blend(ground, line, .28), (3, 9), (25, 9), (30, 15), (60, 15), (60, 55), (3, 55))
        fill(c, ground, (3, 22), (61, 22), (61, 56), (3, 56))
        cell = 4.15 if size < 88 else 2.9
        count = round(58 / cell)
        step = 58 / count
        edge(c, '=', 3, 12.2, step, round(22 / step), cell, line)
        write(c, '\\', 25, 15.4, cell * 1.15, line)
        edge(c, '=', 30, 18, step, round(31 / step), cell, line)
        edge(c, '=', 3, 24.6, step, count, cell, line)
        edge(c, '=', 3, 57.4, step, count, cell, line)
        for x in (1.3, 62.7 - cell):
            edge(c, '|', x, 28.6, cell * 1.38, int(30 / (cell * 1.38)), cell, line, True)
        for x in (1.3, 62.7 - cell):
            write(c, '+', x, 24.6, cell, ink)
            write(c, '+', x, 57.4, cell, ink)
        if size >= 88:
            for n in range(9):
                write(c, '.:' * 9, 6, 29 + n * 3.1, 2.9, blend(ground, line, .16))
            wide = max(map(len, rows)) * 6.4 / 2 + 2
            fill(c, ground, (32 - wide, 27), (32 + wide, 27), (32 + wide, 53), (32 - wide, 53))
        picture(c, rows, (8, 26, 48, 28), ink, 10 if len(rows) == 1 else 6.4)
        return surface
    fill(c, ground, (9, 3), (45, 3), (55, 13), (55, 61), (9, 61))
    fill(c, blend(ground, line, .35), (45, 3), (55, 13), (45, 13))
    cell = 4.15 if size < 88 else 2.9
    edge(c, '=', 10, 5.4, cell, round(34 / cell), cell, line)
    edge(c, '=', 10, 62.4, 44 / round(44 / cell), round(44 / cell), cell, line)
    edge(c, '|', 9 - cell / 2, 9.6, cell * 1.38, int(53 / (cell * 1.38)), cell, line, True)
    edge(c, '|', 55 - cell / 2, 18.6, cell * 1.38, int(44 / (cell * 1.38)), cell, line, True)
    for n in range(round(9 / (cell * .9))):
        write(c, '\\', 45 + n * cell * .9, 7.4 + n * cell * .9, cell, line)
    edge(c, '-', 45, 15, cell, round(9 / cell), cell, line)
    for x, y in ((9 - cell / 2, 5.4), (9 - cell / 2, 62.4), (55 - cell / 2, 62.4)):
        write(c, '+', x, y, cell, ink)
    if size >= 88:
        write(c, '.:.:.:.:.:', 13, 10.4, 2.9, faint)
        write(c, '::::::::::::', 14, 59, 2.9, faint)
    picture(c, rows, (11, 14, 42, 24), ink, 5.3)
    fill(c, line, (4, 39), (60, 39), (60, 56), (4, 56))
    cell = min(52 / len(word), 9.2)
    write(c, word, 32 - len(word) * cell / 2, 47.5 + cell * .605, cell, words, .02)
    return surface
