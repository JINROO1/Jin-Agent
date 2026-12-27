# Receta VHS (https://github.com/charmbracelet/vhs) para generar capturas reales de Jin Agent
# Uso tras compilar el binario `jin`:
#   cargo build --release -p jin-cli
#   export PATH="$PWD/target/release:$PATH"
#   vhs docs/assets/capture.tape

Output docs/assets/jin-demo.gif

Set FontSize 15
Set Width 1280
Set Height 720
Set Theme "TokyoNight"
Set Padding 18

Type "jin"
Enter
Sleep 1500ms

Type "/provider"
Enter
Sleep 1800ms
Escape
Sleep 600ms

Type "/agent new"
Enter
Sleep 1500ms
Type "architect"
Tab
Type "Arquitecto Rust"
Tab
Type "Coordina revisiones y pruebas"
Tab
Tab
Tab
Tab
Type "Eres un arquitecto Rust senior. Delega auditorías a 'reviewer'."
Sleep 2000ms
Escape
Escape
Sleep 500ms

Type "/quit"
Enter
