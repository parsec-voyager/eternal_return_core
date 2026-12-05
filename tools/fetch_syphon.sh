#!/bin/zsh
# fetch_syphon.sh: Syphon (macOS's frame sharing between video apps: Resolume, VDMX, OBS and the like read it; BSD
# licence) built for the extension's spectator output (crates/godot/src/syphon.rs), into godot/bin/Syphon.framework,
# beside the extension's dylib, which loads it from there when a Syphon server is started (nothing links against it:
# the extension builds and runs without it). Not kept in git: the source of the commit named below is fetched from
# Syphon's own GitHub repository into target/syphon/<commit>/download (a folder of its own; nothing in it is run) and
# compiled here with the Command Line Tools' clang, the framework's Xcode project unused (xcodebuild needs Xcode). The
# one thing Xcode did that the Command Line Tools can't, compile the server's two Metal shaders into a metallib, is done
# by Metal at run time instead (tools/syphon/runtime_shaders.patch). Its licence goes in the framework's Resources.
# Also builds target/syphon/syphon_check, the check that a server's frames arrive (tools/syphon/syphon_check.m).
# A framework already there from this commit is left as it is (--force: built again).
SYPHON=f4761677a45b8034a3c2069ec0f3d2553da81fba
set -u
root=${0:A:h:h}
target=$root/godot/bin/Syphon.framework
work=$root/target/syphon/$SYPHON
check=$root/target/syphon/syphon_check
if [[ ${1:-} != --force ]] && [[ -f $target/Resources/commit ]] && [[ $(<$target/Resources/commit) == $SYPHON ]] \
    && [[ -x $check ]]; then
  echo "Syphon $SYPHON: there"
  exit 0
fi
command -v clang > /dev/null || { echo "no clang: xcode-select --install (the Command Line Tools)"; exit 1; }
rm -rf $work
mkdir -p $work/download/src $work/gen $work/obj $work/framework
url=https://github.com/Syphon/Syphon-Framework/archive/$SYPHON.tar.gz
curl -sfL -o $work/download/source.tar.gz $url || { echo "not found: $url"; exit 1; }
tar -xzf $work/download/source.tar.gz -C $work/download/src --strip-components 1 || exit 1
src=$work/download/src
patch -s -p1 -d $src < $root/tools/syphon/runtime_shaders.patch || { echo "the patch doesn't apply to $SYPHON"; exit 1; }
# The shaders' source as a C string, its types header in place of its #include (runtime_shaders.patch)
{
  print -r -- '// Made by tools/fetch_syphon.sh from SyphonMetalShaders.metal, SyphonServerMetalTypes.h inlined'
  print -r -- 'static const char *SyphonMetalShadersSource ='
  awk -v types=$src/SyphonServerMetalTypes.h \
    '/#include "SyphonServerMetalTypes.h"/ { while ((getline line < types) > 0) print line; next } { print }' \
    $src/SyphonMetalShaders.metal | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/^/"/' -e 's/$/\\n"/'
  print -r -- ';'
} > $work/gen/SyphonMetalShadersSource.h
# The framework as Xcode lays it out: Versions/A with Current and the top level's links to it
fw=$work/framework/Syphon.framework
mkdir -p $fw/Versions/A/Headers $fw/Versions/A/Resources $fw/Versions/A/Modules
# (the headers the Xcode project makes public)
for header in Syphon SyphonClient SyphonClientBase SyphonImage SyphonImageBase SyphonMetalClient SyphonMetalServer \
    SyphonOpenGLClient SyphonOpenGLImage SyphonOpenGLServer SyphonServer SyphonServerBase SyphonServerDirectory \
    SyphonSubclassing; do
  cp $src/$header.h $fw/Versions/A/Headers/ || exit 1
done
cp $src/Syphon.modulemap $fw/Versions/A/Modules/module.modulemap
sed -e 's/\${EXECUTABLE_NAME}/Syphon/' -e 's/\$(PRODUCT_BUNDLE_IDENTIFIER)/info.v002.Syphon/' \
  -e 's/\${PRODUCT_NAME}/Syphon/' $src/Info.plist > $fw/Versions/A/Resources/Info.plist
cp $src/License.txt $fw/Versions/A/Resources/License.txt
echo $SYPHON > $fw/Versions/A/Resources/commit
ln -s A $fw/Versions/Current
for link in Syphon Headers Resources Modules; do
  ln -s Versions/Current/$link $fw/$link
done
# Compiled as the Xcode project's Release (ARC, its prefix header, SYPHON_CORE_SHARE), for both of the Mac's
# architectures, Apple's linker signing it as it does every arm64 binary it makes
flags=(-arch arm64 -arch x86_64 -mmacosx-version-min=11.0 -O2)
for file in $src/*.m $src/*.c; do
  extra=()
  [[ $file == *.m ]] && extra=(-fobjc-arc -fobjc-weak)
  clang $flags $extra -c -include $src/Syphon_Prefix.pch -DSYPHON_CORE_SHARE -DGL_SILENCE_DEPRECATION \
    -Wno-deprecated-declarations -F $work/framework -I $work/gen -I $src $file -o $work/obj/${file:t:r}.o \
    || { echo "didn't compile: ${file:t}"; exit 1; }
done
clang $flags -dynamiclib -fobjc-link-runtime -install_name @rpath/Syphon.framework/Versions/A/Syphon \
  -compatibility_version 1 -current_version 1 -exported_symbols_list $src/Exported_Symbols.exp -dead_strip \
  -framework Cocoa -framework IOSurface -framework Metal -framework OpenGL $work/obj/*.o \
  -o $fw/Versions/A/Syphon || { echo "didn't link"; exit 1; }
# The check, linked against the framework where it's built
clang $flags -fobjc-arc -F $work/framework -framework Syphon -framework Cocoa -framework Metal -framework IOSurface \
  -framework ImageIO -framework UniformTypeIdentifiers -Wl,-rpath,$work/framework $root/tools/syphon/syphon_check.m \
  -o $check || { echo "the check didn't build"; exit 1; }
# Beside the dylib, moved into place (never written over: a running Godot may have the old one loaded)
mkdir -p $root/godot/bin
rm -rf $target.new
cp -R $fw $target.new
rm -rf $target
mv $target.new $target
echo "Syphon $SYPHON: built into $target (the check: $check)"
