# Evaluates the service modules of two tools, one with `restartSec` and `path`
# and one without, in a Linux and a Darwin home against Home Manager's option
# definitions. Every field is asserted during evaluation, so neither home is
# built. On a Linux host the unit files of a host home are also built, checked
# and copied to $out.
{ pkgs, nixpkgs, home-manager }:
let
  inherit (pkgs) lib;
  hostSystem = pkgs.stdenv.hostPlatform.system;

  tools = [
    {
      args = {
        optionName = "notes-web";
        pname = "notes";
        envPrefix = "NOTES";
        subcommand = "web";
        defaultPort = 7733;
        description = "notes web server";
        restartSec = "5";
        path = pkgs: [ pkgs.git ];
      };
      logName = "notes-web";
    }
    {
      args = {
        optionName = "review";
        pname = "review";
        envPrefix = "REVIEW";
        subcommand = "serve";
        defaultPort = 7878;
        description = "review server";
      };
      logName = "review";
    }
  ];

  # Built by the host whichever system's home names it. The name holds that
  # system, so an assertion sees which package of `self` the module chose.
  stub = tool: system: pkgs.writeTextFile {
    name = "${tool.args.pname}-stub-${system}";
    destination = "/bin/${tool.args.pname}";
    executable = true;
    text = "#!${pkgs.runtimeShell}\n";
  };

  home = tool: system: settings: homeWith tool system settings { };

  # `home` with one more module.
  homeWith = tool: system: settings: extra:
    let
      self.packages.${system}.default = stub tool system;
      homePkgs = nixpkgs.legacyPackages.${system};
    in
    (home-manager.lib.homeManagerConfiguration {
      pkgs = homePkgs;
      modules = [
        (import ../mk-service-module.nix (tool.args // { inherit self; }))
        {
          home.username = "tester";
          home.homeDirectory =
            if homePkgs.stdenv.hostPlatform.isDarwin then "/Users/tester" else "/home/tester";
          home.stateVersion = "25.11";
          services.${tool.args.optionName} = settings;
        }
        extra
      ];
    }).config;

  enabled = { enable = true; extraArgs = [ "--bind" "0.0.0.0" ]; };

  testsFor = tool:
    let
      inherit (tool.args) optionName pname envPrefix subcommand defaultPort description;
      hasExtras = tool.args ? restartSec;
      message = "services.${optionName} supports only macOS (launchd) and Linux (a systemd user service)";
      assertionsOf = config: builtins.filter (a: a.message == message) config.assertions;

      linux = home tool "x86_64-linux" enabled;
      darwin = home tool "aarch64-darwin" enabled;
      disabled = system: home tool system { };
      escaped = home tool "x86_64-linux" { enable = true; extraArgs = [ "100%" "$HOME" "a b" ]; };

      # A space would split an unquoted assignment and `%n` would expand.
      awkward = system: homeWith tool system
        {
          enable = true;
          environment = {
            "${envPrefix}_LOG" = "debug";
            QUOTED = ''a "b" \c $d'';
          };
        }
        { xdg.dataHome = "/srv/My Data/50%n"; };

      exec = system: "\"${stub tool system}/bin/${pname}\" \"${subcommand}\" \"--port\" \"${toString defaultPort}\"";
      linuxDb = ''"${envPrefix}_DB=/home/tester/.local/share/${pname}/${pname}.db"'';
      linuxGit = nixpkgs.legacyPackages.x86_64-linux.git;
      darwinGit = nixpkgs.legacyPackages.aarch64-darwin.git;

      defaults = system:
        let config = disabled system; cfg = config.services.${optionName}; in {
          "test ${pname} ${system} option defaults" = {
            expr = {
              inherit (cfg) enable port extraArgs;
              package = "${cfg.package}";
            };
            expected = {
              enable = false;
              port = defaultPort;
              extraArgs = [ ];
              package = "${stub tool system}";
            };
          };
          "test ${pname} ${system} disabled defines nothing" = {
            expr = [
              (config.systemd.user.services ? ${optionName})
              (config.launchd.agents ? ${optionName})
              (assertionsOf config)
            ];
            expected = [ false false [ ] ];
          };
        };
    in
    defaults "x86_64-linux" // defaults "aarch64-darwin" // {
      "test ${pname} linux assertion" = {
        expr = assertionsOf linux;
        expected = [{ assertion = true; inherit message; }];
      };
      "test ${pname} darwin assertion" = {
        expr = assertionsOf darwin;
        expected = [{ assertion = true; inherit message; }];
      };

      "test ${pname} linux unit" = {
        expr = {
          # Home Manager adds its own empty fields to Unit.
          inherit (linux.systemd.user.services.${optionName}.Unit) Description;
          inherit (linux.systemd.user.services.${optionName}) Service Install;
          launchd = linux.launchd.agents ? ${optionName};
        };
        expected = {
          Description = description;
          # The option type turns the one string into a list of one line.
          Service = {
            ExecStart = [ "${exec "x86_64-linux"} \"--bind\" \"0.0.0.0\"" ];
            Restart = "always";
            # The module writes the variables in name order.
            Environment = lib.sort lib.lessThan (
              lib.optional hasExtras
                ''"PATH=${linuxGit}/bin:/run/current-system/sw/bin:/usr/local/bin:/usr/bin:/bin"''
              ++ [ linuxDb ]
            );
            # Without a delay a quick failure reaches systemd's start limit,
            # which ends the restarts.
            RestartSec = if hasExtras then "5" else 5;
          };
          Install.WantedBy = [ "default.target" ];
          launchd = false;
        };
      };

      "test ${pname} linux escapes each word" = {
        expr = escaped.systemd.user.services.${optionName}.Service.ExecStart;
        expected = [ "${exec "x86_64-linux"} \"100%%\" \"$$HOME\" \"a b\"" ];
      };

      "test ${pname} linux quotes the environment" = {
        expr = builtins.filter (line: !lib.hasPrefix ''"PATH='' line)
          (awkward "x86_64-linux").systemd.user.services.${optionName}.Service.Environment;
        expected = lib.sort lib.lessThan [
          ''"QUOTED=a \"b\" \\c $d"''
          ''"${envPrefix}_DB=/srv/My Data/50%%n/${pname}/${pname}.db"''
          ''"${envPrefix}_LOG=debug"''
        ];
      };

      "test ${pname} darwin environment" = {
        expr = removeAttrs
          (awkward "aarch64-darwin").launchd.agents.${optionName}.config.EnvironmentVariables
          [ "PATH" ];
        expected = {
          "${envPrefix}_DB" = "/srv/My Data/50%n/${pname}/${pname}.db";
          "${envPrefix}_LOG" = "debug";
          QUOTED = ''a "b" \c $d'';
        };
      };

      "test ${pname} darwin agent" = {
        expr =
          let agent = darwin.launchd.agents.${optionName}; in {
            inherit (agent) enable;
            inherit (agent.config)
              ProgramArguments RunAtLoad KeepAlive EnvironmentVariables
              StandardOutPath StandardErrorPath;
            systemd = darwin.systemd.user.services ? ${optionName};
          };
        expected = {
          enable = true;
          ProgramArguments = [
            "${stub tool "aarch64-darwin"}/bin/${pname}"
            subcommand
            "--port"
            (toString defaultPort)
            "--bind"
            "0.0.0.0"
          ];
          RunAtLoad = true;
          KeepAlive = true;
          EnvironmentVariables = {
            "${envPrefix}_DB" = "/Users/tester/.local/share/${pname}/${pname}.db";
          } // lib.optionalAttrs hasExtras { PATH = "${darwinGit}/bin:/usr/bin:/bin"; };
          StandardOutPath = "/Users/tester/Library/Logs/${tool.logName}.log";
          StandardErrorPath = "/Users/tester/Library/Logs/${tool.logName}.err.log";
          systemd = false;
        };
      };
    };

  failures = lib.runTests (lib.mergeAttrsList (map testsFor tools));

  # Only a Linux host can build the unit file that Home Manager renders.
  checkUnit = tool:
    let
      name = "${tool.args.optionName}.service";
      unit = (home tool hostSystem enabled).xdg.configFile."systemd/user/${name}".source;
    in
    ''
      cp ${unit} $out/${name}
      if [[ $(grep -c '^ExecStart=' $out/${name}) != 1 ]]; then
        echo '${name}: expected one ExecStart line' >&2
        cat $out/${name} >&2
        exit 1
      fi
      line=$(grep '^ExecStart=' $out/${name})
      for word in ${toString tool.args.defaultPort} --bind 0.0.0.0; do
        if [[ $line != *"\"$word\""* ]]; then
          echo "${name}: ExecStart lacks $word: $line" >&2
          exit 1
        fi
      done
    '';
in
assert lib.assertMsg (failures == [ ])
  "service module: ${lib.generators.toPretty { } failures}";
pkgs.runCommand "service-module-check" { } (
  ''
    mkdir $out
  ''
    + lib.optionalString pkgs.stdenv.hostPlatform.isLinux (lib.concatMapStrings checkUnit tools)
)
