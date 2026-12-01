# A Home Manager module that defines `services.<optionName>`: one server of a
# tool as a user service, a launchd agent on macOS and a systemd user service on
# Linux. On macOS output goes to ~/Library/Logs/<logName>.log and .err.log; on
# Linux it goes to the user journal.
#
# `self` is the tool's flake, which supplies the default package. `path` takes
# `pkgs` and returns the packages the server runs by name.
{ self
, optionName
, pname
, envPrefix
, subcommand
, defaultPort
, description
, binary ? pname
, logName ? optionName
, restartSec ? null
, path ? (pkgs: [ ])
}:
{ config, lib, pkgs, ... }:
let
  cfg = config.services.${optionName};
  inherit (pkgs.stdenv.hostPlatform) isDarwin isLinux;
  inherit (import (pkgs.path + "/nixos/lib/utils.nix") { inherit config lib pkgs; })
    escapeSystemdExecArgs;

  command = [ "${cfg.package}/bin/${binary}" subcommand "--port" (toString cfg.port) ]
    ++ cfg.extraArgs;

  serverPath = path pkgs;
  # Neither launchd nor systemd passes the shell's XDG_DATA_HOME, and the server
  # and the command line find each other through the database path. Both also give
  # a service a PATH without the Nix profile, and a PATH set here replaces theirs,
  # so it ends with the standard directories.
  environment = standardDirs:
    { "${envPrefix}_DB" = "${config.xdg.dataHome}/${pname}/${pname}.db"; }
    // lib.optionalAttrs (serverPath != [ ]) {
      PATH = "${lib.makeBinPath serverPath}:${standardDirs}";
    };

  logs = "${config.home.homeDirectory}/Library/Logs";
in
{
  options.services.${optionName} = {
    enable = lib.mkEnableOption "the ${description} as a user service";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "${pname}.packages.\${system}.default";
      description = "The ${pname} package to run. Install the same one for the command line.";
    };

    port = lib.mkOption {
      type = lib.types.port;
      default = defaultPort;
      description = "The port, passed as `${binary} ${subcommand} --port`.";
    };

    extraArgs = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "--bind" "0.0.0.0" ];
      description = ''
        Further `${binary} ${subcommand}` arguments, each passed as written.
        Do not pass `--port`; set `services.${optionName}.port` instead.
      '';
    };
  };

  config = lib.mkMerge [
    (lib.mkIf cfg.enable {
      assertions = [
        {
          assertion = isDarwin || isLinux;
          message = "services.${optionName} supports only macOS (launchd) and Linux (a systemd user service)";
        }
      ];
    })

    (lib.mkIf (cfg.enable && isDarwin) {
      launchd.agents.${optionName} = {
        enable = true;
        config = {
          ProgramArguments = command;
          RunAtLoad = true;
          KeepAlive = true;
          EnvironmentVariables = environment "/usr/bin:/bin";
          StandardOutPath = "${logs}/${logName}.log";
          StandardErrorPath = "${logs}/${logName}.err.log";
        };
      };
    })

    (lib.mkIf (cfg.enable && isLinux) {
      systemd.user.services.${optionName} = {
        Unit.Description = description;
        Service = {
          # One string: Home Manager writes a list as one ExecStart line for
          # each word, which systemd refuses.
          ExecStart = escapeSystemdExecArgs command;
          Restart = "always";
          Environment = lib.mapAttrsToList (name: value: "${name}=${value}")
            (environment "/run/current-system/sw/bin:/usr/local/bin:/usr/bin:/bin");
        } // lib.optionalAttrs (restartSec != null) { RestartSec = restartSec; };
        Install.WantedBy = [ "default.target" ];
      };
    })
  ];
}
