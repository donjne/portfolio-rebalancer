import * as anchor from "@coral-xyz/anchor";
import { Program, BN } from "@coral-xyz/anchor";
import { PortfolioRebalancer } from "../target/types/portfolio_rebalancer";
import {
  TOKEN_PROGRAM_ID,
  ASSOCIATED_TOKEN_PROGRAM_ID,
  createMint,
  createAssociatedTokenAccount,
  mintTo,
  getAssociatedTokenAddress,
  createAccount,
  getAccount,
} from "@solana/spl-token";
import { expect } from "chai";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";

describe("portfolio-rebalancer", () => {
  // Configure the client to use the local cluster
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.PortfolioRebalancer as Program<PortfolioRebalancer>;

  // Test accounts
  let manager: anchor.web3.Keypair;
  let tokenMint: anchor.web3.PublicKey;
  let portfolioPda: anchor.web3.PublicKey;
  let portfolioBump: number;
  let treasuryAuthorityPda: anchor.web3.PublicKey;
  let treasuryTokenAccount: anchor.web3.PublicKey;
  const strategyTokenAccounts: anchor.web3.PublicKey[] = [];
  // Strategy test data
  const strategyIds = [
    anchor.web3.Keypair.generate().publicKey,
    anchor.web3.Keypair.generate().publicKey,
    anchor.web3.Keypair.generate().publicKey,
  ];

  before(async () => {
    const localKeypairPath = path.join(os.homedir(), ".config", "solana", "id.json");
    const localKeypairData = JSON.parse(fs.readFileSync(localKeypairPath, "utf-8"));
    const localKeypair = anchor.web3.Keypair.fromSecretKey(new Uint8Array(localKeypairData));
    // Generate manager keypair and fund it
    manager = localKeypair;

    // Airdrop SOL to manager (uncomment if needed)
    // const airdropTx = await provider.connection.requestAirdrop(
    //   manager.publicKey,
    //   2 * anchor.web3.LAMPORTS_PER_SOL
    // );
    // await provider.connection.confirmTransaction(airdropTx);

    // Create a test token mint
    tokenMint = await createMint(
      provider.connection,
      manager, // payer
      manager.publicKey, // mint authority
      null, // freeze authority
      9 // decimals
    );

    // Derive portfolio PDA
    [portfolioPda, portfolioBump] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("portfolio"), manager.publicKey.toBuffer()],
      program.programId
    );

    // Derive treasury authority PDA
    [treasuryAuthorityPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("treasury"), portfolioPda.toBuffer()],
      program.programId
    );

    // Create a non-ATA token account for the treasury, owned by treasuryAuthorityPda
    const treasuryTokenAccountKeypair = anchor.web3.Keypair.generate();
    treasuryTokenAccount = treasuryTokenAccountKeypair.publicKey;
    await createAccount(
      provider.connection,
      manager, // payer
      tokenMint,
      treasuryAuthorityPda, // owner
      treasuryTokenAccountKeypair // keypair for the new account
    );

    console.log("Setup completed:");
    console.log("  Manager:", manager.publicKey.toString());
    console.log("  Token Mint:", tokenMint.toString());
    console.log("  Portfolio PDA:", portfolioPda.toString());
    console.log("  Treasury Token Account:", treasuryTokenAccount.toString());
  });

  it("1. Initialize Portfolio", async () => {
    const tx = await program.methods
      .initializePortfolio(
        manager.publicKey, // manager
        25, // rebalance_threshold (25%)
        new BN(3600) // min_rebalance_interval 
      )
      .accounts({
        // @ts-ignore
        portfolio: portfolioPda,
        payer: provider.wallet.publicKey,
        manager: manager.publicKey,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .rpc();

    console.log("Initialize portfolio tx:", tx);

    // Verify portfolio was created correctly
    const portfolio = await program.account.portfolio.fetch(portfolioPda);
    expect(portfolio.manager.toString()).to.equal(manager.publicKey.toString());
    expect(portfolio.rebalanceThreshold).to.equal(25);
    expect(portfolio.totalStrategies).to.equal(0);
    expect(portfolio.emergencyPause).to.equal(false);
  });

 it("2. Register Strategies", async () => {
    interface ProtocolType {
      stableLending?: {
        poolId: anchor.web3.PublicKey;
        utilization: number; // u16 in Rust
        reserveAddress: anchor.web3.PublicKey;
      };
      yieldFarming?: {
        pairId: anchor.web3.PublicKey;
        rewardMultiplier: number; // u8 in Rust
        tokenAMint: anchor.web3.PublicKey;
        tokenBMint: anchor.web3.PublicKey;
        feeTier: number; // u16 in Rust
      };
      liquidStaking?: {
        validatorId: anchor.web3.PublicKey;
        commission: number; // u16 in Rust
        stakePool: anchor.web3.PublicKey;
        unstakeDelay: number; // u32 in Rust
      };
    }

    interface Strategy {
      id: anchor.web3.PublicKey;
      protocolType: ProtocolType;
      initialBalance: anchor.BN;
    }

    const strategies: Strategy[] = [
      {
        id: strategyIds[0],
        protocolType: {
          stableLending: {
            poolId: anchor.web3.Keypair.generate().publicKey,
            utilization: 7500, // Valid: <= 10000 (u16)
            reserveAddress: anchor.web3.Keypair.generate().publicKey,
          },
        } as ProtocolType,
        initialBalance: new BN(100_000_000), // 0.1 SOL, satisfies StableLending
      },
      {
        id: strategyIds[1],
        protocolType: {
          yieldFarming: {
            pairId: anchor.web3.Keypair.generate().publicKey,
            rewardMultiplier: 3, // Valid: 1–10 (u8)
            tokenAMint: tokenMint,
            tokenBMint: anchor.web3.Keypair.generate().publicKey,
            feeTier: 300, // Valid: <= 1000 (u16)
          },
        } as ProtocolType,
        initialBalance: new BN(500_000_000), // 0.5 SOL, satisfies YieldFarming
      },
      {
        id: strategyIds[2],
        protocolType: {
          liquidStaking: {
            validatorId: anchor.web3.Keypair.generate().publicKey,
            commission: 500, // Valid: <= 1000 (u16)
            stakePool: anchor.web3.Keypair.generate().publicKey,
            unstakeDelay: 10, // Valid: <= 50 (u32)
          },
        } as ProtocolType,
        initialBalance: new BN(1_000_000_000), // 1 SOL, satisfies LiquidStaking
      },
    ];

    for (let i = 0; i < strategies.length; i++) {
      const strategy = strategies[i];

      // Ensure tokenAMint and tokenBMint are different for YieldFarming
      if (strategy.protocolType.yieldFarming) {
        expect(strategy.protocolType.yieldFarming.tokenAMint.toString()).not.to.equal(
          strategy.protocolType.yieldFarming.tokenBMint.toString(),
          "tokenAMint and tokenBMint must be different"
        );
      }
      // Derive strategy PDA
      const [strategyPda] = anchor.web3.PublicKey.findProgramAddressSync(
        [Buffer.from("strategy"), portfolioPda.toBuffer(), strategy.id.toBuffer()],
        program.programId
      );

      const [positionPda] = anchor.web3.PublicKey.findProgramAddressSync(
        [Buffer.from("position"), strategyPda.toBuffer()],
        program.programId
      );

      try {
        const tx = await program.methods
          .registerStrategy(
            // @ts-ignore
            strategy.id,
            strategy.protocolType,
            strategy.initialBalance
          )
          .accounts({
            // @ts-ignore
            portfolio: portfolioPda,
            strategy: strategyPda,
            position: positionPda,
            manager: manager.publicKey,
            systemProgram: anchor.web3.SystemProgram.programId,
          })
          .signers([manager])
          .rpc();
        console.log(`Register strategy ${i + 1} tx:`, tx);
      } catch (error) {
        console.error(`Failed to register strategy ${i + 1}:`, error);
        throw error;
      }

      // Verify strategy was registered
      const strategyAccount = await program.account.strategy.fetch(strategyPda);
      expect(strategyAccount.strategyId.toString()).to.equal(strategy.id.toString());
      expect(strategyAccount.currentBalance.toString()).to.equal(strategy.initialBalance.toString());
    }

    // Verify portfolio total strategies updated
    const portfolio = await program.account.portfolio.fetch(portfolioPda);
    expect(portfolio.totalStrategies).to.equal(3);
  });

  it("3. Deposit to Strategies", async () => {
    const depositAmount = new BN(1000 * 10 ** 9); // 1000 tokens

    for (let i = 0; i < strategyIds.length; i++) {
      const strategyId = strategyIds[i];

      // Derive PDAs
      const [strategyPda] = anchor.web3.PublicKey.findProgramAddressSync(
        [Buffer.from("strategy"), portfolioPda.toBuffer(), strategyId.toBuffer()],
        program.programId
      );

      const [positionPda] = anchor.web3.PublicKey.findProgramAddressSync(
        [Buffer.from("position"), strategyPda.toBuffer()],
        program.programId
      );

      const [strategyAuthorityPda] = anchor.web3.PublicKey.findProgramAddressSync(
        [Buffer.from("strategy_authority"), strategyPda.toBuffer()],
        program.programId
      );

      // Create manager's token account if it doesn't exist
      const managerTokenAccount = await getAssociatedTokenAddress(
        tokenMint,
        manager.publicKey
      );

      try {
        await createAssociatedTokenAccount(
          provider.connection,
          manager,
          tokenMint,
          manager.publicKey
        );
      } catch (e) {
        // Account might already exist
      }
      // Mint tokens to manager
      await mintTo(
        provider.connection,
        manager,
        tokenMint,
        managerTokenAccount,
        manager.publicKey,
        Number(depositAmount.toString())
      );

      // Create strategy token account (non-ATA, owned by strategyAuthorityPda)
      const strategyTokenAccountKeypair = anchor.web3.Keypair.generate();
      const strategyTokenAccount = strategyTokenAccountKeypair.publicKey;
      await createAccount(
        provider.connection,
        manager,
        tokenMint,
        strategyAuthorityPda,
        strategyTokenAccountKeypair
      );
      strategyTokenAccounts.push(strategyTokenAccount)
      const tx = await program.methods
        .depositToStrategy(depositAmount)
        .accounts({
          // @ts-ignore
          portfolio: portfolioPda,
          strategy: strategyPda,
          position: positionPda,
          managerTokenAccount,
          strategyTokenAccount,
          tokenMint,
          strategyAuthority: strategyAuthorityPda,
          manager: manager.publicKey,
          tokenProgram: TOKEN_PROGRAM_ID,
          associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .signers([manager])
        .rpc();

      console.log(`Deposit to strategy ${i + 1} tx:`, tx);

      const initialBalances = [
        new BN(100_000_000), // StableLending: 0.1 SOL
        new BN(500_000_000), // YieldFarming: 0.5 SOL
        new BN(1_000_000_000), // LiquidStaking: 1 SOL
      ];

      // Verify deposit
      const strategyAccount = await program.account.strategy.fetch(strategyPda);
      const expectedBalance = initialBalances[i].add(depositAmount);
      expect(strategyAccount.currentBalance.toString()).to.equal(expectedBalance.toString());
    }
  });

  it("4. Update Performance", async () => {
    // Add delay to simulate passage of time (300 seconds + buffer)
    await new Promise((resolve) => setTimeout(resolve, 51000)); // changed to 51 seconds to avoid waiting for the standard 300 seconds
    const performanceData = [
      { yield: 15000, volatility: 2000, balance: 1000 * 10 ** 9 }, // High performance
      { yield: 10000, volatility: 5000, balance: 1000 * 10 ** 9 }, // Medium performance
      { yield: 3000, volatility: 8000, balance: 1000 * 10 ** 9 }, // Low performance
    ];

    for (let i = 0; i < strategyIds.length; i++) {
      const strategyId = strategyIds[i];
      const perf = performanceData[i];

      const [strategyPda] = anchor.web3.PublicKey.findProgramAddressSync(
        [Buffer.from("strategy"), portfolioPda.toBuffer(), strategyId.toBuffer()],
        program.programId
      );

      const tx = await program.methods
        .updatePerformance(
          strategyId,
          new BN(perf.yield),
          perf.volatility,
          new BN(perf.balance)
        )
        .accounts({
          // @ts-ignore
          portfolio: portfolioPda,
          strategy: strategyPda,
          manager: manager.publicKey,
        })
        .signers([manager])
        .rpc();

      console.log(`Update performance ${i + 1} tx:`, tx);

      // Verify performance update
      const strategyAccount = await program.account.strategy.fetch(strategyPda);
      expect(strategyAccount.yieldRate.toString()).to.equal(perf.yield.toString());
      expect(strategyAccount.volatilityScore).to.equal(perf.volatility);
      expect(strategyAccount.performanceScore.toNumber()).to.be.greaterThan(0);
    }
  });

  it("5. Execute Ranking Cycle", async () => {
    await new Promise((resolve) => setTimeout(resolve, 61000)); // 61 seconds
    // Get all strategy PDAs
    const strategyPdas = strategyIds.map((strategyId) => {
      return anchor.web3.PublicKey.findProgramAddressSync(
        [Buffer.from("strategy"), portfolioPda.toBuffer(), strategyId.toBuffer()],
        program.programId
      )[0];
    });

    // Get strategy account infos for remaining accounts
    const strategyAccountInfos = await Promise.all(
      strategyPdas.map((pda) => provider.connection.getAccountInfo(pda))
    );

    const tx = await program.methods
      .executeRankingCycle()
      .accounts({
        // @ts-ignore
        portfolio: portfolioPda,
        manager: manager.publicKey,
      })
      .remainingAccounts(
        strategyPdas.map((pda) => ({
          pubkey: pda,
          isSigner: false,
          isWritable: true,
        }))
      )
      .signers([manager])
      .rpc();

    console.log("Execute ranking cycle tx:", tx);

    // Verify rankings were assigned
    const strategies = await Promise.all(
      strategyPdas.map((pda) => program.account.strategy.fetch(pda))
    );

    strategies.forEach((strategy, index) => {
      console.log(
        `Strategy ${index + 1}: Score=${strategy.performanceScore.toString()}, Rank=${strategy.percentileRank}`
      );
      expect(strategy.percentileRank).to.be.within(0, 100);
    });

    // Verify they're ranked correctly (highest score = highest rank)
    const sortedByScore = [...strategies].sort((a, b) =>
      b.performanceScore.cmp(a.performanceScore)
    );
    expect(sortedByScore[0].percentileRank).to.be.greaterThan(sortedByScore[2].percentileRank);
  });

  it("6. Extract Capital", async () => {
    // Extract from lowest performing strategy (should be strategy 3)
    const [lowestStrategyPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("strategy"), portfolioPda.toBuffer(), strategyIds[2].toBuffer()],
      program.programId
    );

    const [positionPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("position"), lowestStrategyPda.toBuffer()],
      program.programId
    );

    const [strategyAuthorityPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("strategy_authority"), lowestStrategyPda.toBuffer()],
      program.programId
    );

    const strategyTokenAccount = strategyTokenAccounts[2];

    const tx = await program.methods
      .extractCapital()
      .accounts({
        // @ts-ignore
        portfolio: portfolioPda,
        strategy: lowestStrategyPda,
        position: positionPda,
        strategyTokenAccount,
        treasuryTokenAccount,
        tokenMint,
        strategyAuthority: strategyAuthorityPda,
        treasuryAuthority: treasuryAuthorityPda,
        manager: manager.publicKey,
        tokenProgram: TOKEN_PROGRAM_ID,
        associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .signers([manager])
      .rpc();

    console.log("Extract capital tx:", tx);

    // Verify extraction
    const strategy = await program.account.strategy.fetch(lowestStrategyPda);
    expect(strategy.currentBalance.toNumber()).to.be.lessThan(1000 * 10 ** 9);
  });

  it("7. Redistribute Capital", async () => {
    // Redistribute to highest performing strategy (should be strategy 1)
    const [topStrategyPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("strategy"), portfolioPda.toBuffer(), strategyIds[0].toBuffer()],
      program.programId
    );

    const [positionPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("position"), topStrategyPda.toBuffer()],
      program.programId
    );

    const [strategyAuthorityPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("strategy_authority"), topStrategyPda.toBuffer()],
      program.programId
    );

    const strategyTokenAccount = strategyTokenAccounts[0];

    const redistributeAmount = new BN(500 * 10 ** 9); // 500 tokens

    const tx = await program.methods
      .redistributeCapital(
        redistributeAmount,
        { topPerformer: {} } // AllocationType::TopPerformer
      )
      .accounts({
        // @ts-ignore
        portfolio: portfolioPda,
        strategy: topStrategyPda,
        position: positionPda,
        treasuryTokenAccount,
        strategyTokenAccount,
        tokenMint,
        treasuryAuthority: treasuryAuthorityPda,
        strategyAuthority: strategyAuthorityPda,
        manager: manager.publicKey,
        tokenProgram: TOKEN_PROGRAM_ID,
        associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .signers([manager])
      .rpc();

    console.log("Redistribute capital tx:", tx);

    // Verify redistribution
    const strategy = await program.account.strategy.fetch(topStrategyPda);
    expect(strategy.currentBalance.toNumber()).to.be.greaterThan(1000 * 10 ** 9);
  });

  it("8. Withdraw from Strategy", async () => {
    const [strategyPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("strategy"), portfolioPda.toBuffer(), strategyIds[0].toBuffer()],
      program.programId
    );

    const [positionPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("position"), strategyPda.toBuffer()],
      program.programId
    );

    const [strategyAuthorityPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("strategy_authority"), strategyPda.toBuffer()],
      program.programId
    );

    const strategyTokenAccount = strategyTokenAccounts[0];

    const managerTokenAccount = await getAssociatedTokenAddress(
      tokenMint,
      manager.publicKey
    );

    const withdrawAmount = new BN(100 * 10 ** 9); // 100 tokens

    const tx = await program.methods
      .withdrawFromStrategy(withdrawAmount)
      .accounts({
        // @ts-ignore
        portfolio: portfolioPda,
        strategy: strategyPda,
        position: positionPda,
        strategyTokenAccount,
        managerTokenAccount,
        tokenMint,
        strategyAuthority: strategyAuthorityPda,
        manager: manager.publicKey,
        tokenProgram: TOKEN_PROGRAM_ID,
      })
      .signers([manager])
      .rpc();

    console.log("Withdraw from strategy tx:", tx);

    // Verify withdrawal
    const strategy = await program.account.strategy.fetch(strategyPda);
    console.log("Final strategy balance:", strategy.currentBalance.toString());
  });
});