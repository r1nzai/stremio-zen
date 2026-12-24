/* Compiles GPUI's shaders on Linux, for building the Windows app there (specs/installer.md).
 *
 * GPUI's build does it with fxc.exe, which only runs on Windows, and takes them ready made from
 * GPUI_SHADERS_DIR elsewhere. This does what fxc does, by the same Microsoft library, under Wine:
 *
 *   x86_64-w64-mingw32-gcc tools/shaders.c -o shaders.exe
 *   WINEDLLOVERRIDES=d3dcompiler_47=n wine64 shaders.exe shaders.hlsl OUT_FOLDER
 *   tr -d '\r' < shaders.hlsl | sha256sum | cut -d' ' -f1 > OUT_FOLDER/shaders.sha256
 *
 * with Microsoft's own d3dcompiler_47.dll beside shaders.exe, not Wine's. shaders.hlsl is
 * gpui_renderer_d3d11's, of the rev this app pins. The names, profiles and /O3 are its build.rs'.
 */
#include <d3dcompiler.h>
#include <stdio.h>
#include <windows.h>

static const char *MODULES[] = {
    "quad",          "opaque_quad",       "shadow",   "path_tile", "underline", "monochrome_sprite",
    "subpixel_sprite", "polychrome_sprite", "backdrop", "blur",      "layer",
};
static const char *STAGES[][2] = {{"vertex", "vs"}, {"fragment", "ps"}};

int main(int count, char **args) {
    if (count != 3) {
        fprintf(stderr, "shaders.exe shaders.hlsl OUT_FOLDER\n");
        return 2;
    }
    pD3DCompile compile = NULL;
    HMODULE library = LoadLibraryA("d3dcompiler_47.dll");
    if (library) compile = (pD3DCompile)(void *)GetProcAddress(library, "D3DCompile");
    FILE *file = fopen(args[1], "rb");
    if (!compile || !file) {
        fprintf(stderr, "no %s\n", compile ? args[1] : "d3dcompiler_47.dll");
        return 1;
    }
    static char source[1 << 20];
    size_t size = fread(source, 1, sizeof source, file);
    fclose(file);

    int failed = 0;
    for (size_t m = 0; m < sizeof MODULES / sizeof *MODULES; m++)
        for (size_t s = 0; s < 2; s++) {
            char entry[64], profile[16], path[MAX_PATH];
            snprintf(entry, sizeof entry, "%s_%s", MODULES[m], STAGES[s][0]);
            snprintf(profile, sizeof profile, "%s_4_1", STAGES[s][1]);
            snprintf(path, sizeof path, "%s\\%s_%s.cso", args[2], MODULES[m], STAGES[s][1]);
            ID3DBlob *code = NULL, *said = NULL;
            HRESULT made = compile(source, size, "shaders.hlsl", NULL, NULL, entry, profile,
                                   D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &said);
            FILE *out = FAILED(made) ? NULL : fopen(path, "wb");
            if (!out) {
                fprintf(stderr, "%s: %s\n", entry,
                        said ? (char *)said->lpVtbl->GetBufferPointer(said) : "not written");
                failed = 1;
                continue;
            }
            fwrite(code->lpVtbl->GetBufferPointer(code), 1, code->lpVtbl->GetBufferSize(code), out);
            fclose(out);
        }
    return failed;
}
