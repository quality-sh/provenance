import Language
import LeanTarget
import PythonTarget

private def generate (text : String) : Verified.Result (String × String × String) := do
  if let _ :: ("set" :: _) :: _ := Verified.lines text then
    let m ← SetModel.parse text
    return (m.name, "py", PythonTarget.render m)
  let m ← Verified.parse text
  return (m.name, "lean", LeanTarget.render m)

def main : IO Unit := do
  let files ← System.FilePath.readDir "models"
  let domains := files.filter fun f => f.path.extension == some "domain"
  if domains.isEmpty then throw (IO.userError "No domain declarations in models/")
  for file in domains do
    let text ← IO.FS.readFile file.path
    match generate text with
    | .error message => throw (IO.userError s!"{file.path}: {message}")
    | .ok (name, extension, source) =>
      unless file.fileName == name ++ ".domain" do
        throw (IO.userError s!"{file.path}: expected file name {name}.domain")
      IO.FS.writeFile s!"staging/{name}.{extension}" source
